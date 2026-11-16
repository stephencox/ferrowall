import { Suspense, use, useEffect, useRef, useState } from "react";
import { Activity, ArrowDownUp, Cpu, Eye, EyeOff, GripVertical, HardDrive, MemoryStick, Network, Route, Server, ShieldCheck, SlidersHorizontal } from "lucide-react";
import { getJson, useRead } from "../lib/api.js";
import { Boundary, SampleTag, Skeleton } from "./ui.jsx";
import { toRoute } from "../lib/router.js";
import { isFixture } from "../lib/meta.js";
import { TimeSeriesChart, bits, bytes } from "./charts.jsx";
import { useTrafficRates } from "./Reports.jsx";

const ORDER_KEY = "opnsense-dashboard";
const all = ["system", "cpu", "traffic", "interfaces", "firewall", "gateways", "memory", "disk", "services"];

function savedLayout() {
  try {
    const stored = JSON.parse(localStorage.getItem(ORDER_KEY));
    if (stored && Array.isArray(stored.order)) {
      return { order: [...stored.order.filter((id) => all.includes(id)), ...all.filter((id) => !stored.order.includes(id))], hidden: stored.hidden ?? [] };
    }
  } catch {
    // Storage blocked or empty: fall back to the stock layout.
  }
  return { order: all, hidden: [] };
}

const widgets = {
  system: { title: "System information", icon: Server, body: SystemWidget, wide: false },
  cpu: { title: "CPU and load", icon: Cpu, body: LoadWidget, wide: false },
  interfaces: { title: "Interfaces", icon: Network, body: InterfacesWidget, wide: false },
  firewall: { title: "Firewall", icon: ShieldCheck, body: FirewallWidget, wide: false },
  gateways: { title: "Gateways", icon: Route, body: GatewaysWidget, wide: false },
  traffic: { title: "Traffic", icon: ArrowDownUp, body: TrafficWidget, wide: true, url: "/api/diagnostics/traffic/interface" },
  services: { title: "Services", icon: Activity, body: ServicesWidget, url: "/api/core/service/search" },
  memory: { title: "Memory", icon: MemoryStick, body: MemoryWidget, url: "/api/diagnostics/system/system_resources" },
  disk: { title: "Disk", icon: HardDrive, body: DiskWidget, url: "/api/diagnostics/system/system_disk" },
};

export function Dashboard() {
  const [layout, setLayout] = useState(savedLayout);
  const [editing, setEditing] = useState(false);
  const [dragging, setDragging] = useState(null);

  useEffect(() => {
    try {
      localStorage.setItem(ORDER_KEY, JSON.stringify(layout));
    } catch {
      // Not persisted; the layout still works for this visit.
    }
  }, [layout]);

  function move(id, before) {
    if (id === before) return;
    setLayout((current) => {
      const order = current.order.filter((item) => item !== id);
      order.splice(order.indexOf(before), 0, id);
      return { ...current, order };
    });
  }

  function nudge(id, step) {
    setLayout((current) => {
      const order = [...current.order];
      const at = order.indexOf(id);
      const to = Math.max(0, Math.min(order.length - 1, at + step));
      order.splice(at, 1);
      order.splice(to, 0, id);
      return { ...current, order };
    });
  }

  const toggleHidden = (id) =>
    setLayout((current) => ({
      ...current,
      hidden: current.hidden.includes(id) ? current.hidden.filter((item) => item !== id) : [...current.hidden, id],
    }));

  const shown = layout.order.filter((id) => editing || !layout.hidden.includes(id));

  return (
    <>
      <div className="dash-tools">
        <button type="button" className={editing ? "btn primary" : "btn"} onClick={() => setEditing(!editing)} aria-pressed={editing}>
          <SlidersHorizontal size={15} /> {editing ? "Done" : "Arrange widgets"}
        </button>
        {editing ? <span className="faint small">Drag a widget by its handle, or use the arrow keys on the handle. Hide what you do not need.</span> : null}
      </div>
      <div className={editing ? "widgets arranging" : "widgets"}>
        {shown.map((id) => {
          const widget = widgets[id];
          const Body = widget.body;
          const Icon = widget.icon;
          const hidden = layout.hidden.includes(id);
          return (
            <section
              key={id}
              className={["widget", widget.wide ? "wide" : "", hidden ? "muted" : "", dragging === id ? "dragging" : ""].join(" ")}
              draggable={editing}
              onDragStart={(event) => {
                setDragging(id);
                event.dataTransfer.effectAllowed = "move";
              }}
              onDragEnd={() => setDragging(null)}
              onDragOver={(event) => {
                if (!dragging) return;
                event.preventDefault();
                move(dragging, id);
              }}
            >
              <header>
                {editing ? (
                  <button
                    type="button"
                    className="icon grip"
                    aria-label={`Move ${widget.title}. Use arrow keys.`}
                    onKeyDown={(event) => {
                      if (event.key === "ArrowLeft" || event.key === "ArrowUp") nudge(id, -1);
                      if (event.key === "ArrowRight" || event.key === "ArrowDown") nudge(id, 1);
                    }}
                  >
                    <GripVertical size={15} />
                  </button>
                ) : (
                  <Icon size={16} className="widget-icon" />
                )}
                <h2>{widget.title}</h2>
                {widget.url && isFixture(widget.url) ? <SampleTag /> : null}
                <div className="grow" />
                {editing ? (
                  <button type="button" className="icon" aria-label={hidden ? `Show ${widget.title}` : `Hide ${widget.title}`} onClick={() => toggleHidden(id)}>
                    {hidden ? <EyeOff size={15} /> : <Eye size={15} />}
                  </button>
                ) : null}
              </header>
              <Boundary>
                <Suspense fallback={<Skeleton rows={3} />}>
                  <Body />
                </Suspense>
              </Boundary>
            </section>
          );
        })}
      </div>
    </>
  );
}

function SystemWidget() {
  const info = use(useRead("/api/diagnostics/system/system_information"));
  return (
    <dl className="kv">
      <dt>Name</dt>
      <dd className="mono">{info?.name}</dd>
      <dt>Versions</dt>
      <dd>
        {(info?.versions ?? []).map((line) => (
          <div key={line}>{line}</div>
        ))}
      </dd>
      <dt>Updates</dt>
      <dd>
        <a href={`#${toRoute("/ui/core/firmware#status")}`}>{info?.updates}</a>
      </dd>
    </dl>
  );
}

// Polls system_time every 5 s and keeps a short history for the sparkline.
function LoadWidget() {
  const [samples, setSamples] = useState([]);
  const [time, setTime] = useState(null);
  const [error, setError] = useState("");
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    async function tick() {
      try {
        const next = await getJson("/api/diagnostics/system/system_time");
        if (!alive.current) return;
        setTime(next);
        const one = Number.parseFloat(String(next?.loadavg ?? "").split(",")[0]);
        if (Number.isFinite(one)) setSamples((current) => [...current.slice(-59), one]);
        setError("");
      } catch (err) {
        if (alive.current) setError(String(err.message || err));
      }
    }
    tick();
    const timer = setInterval(() => document.visibilityState === "visible" && tick(), 5000);
    return () => {
      alive.current = false;
      clearInterval(timer);
    };
  }, []);

  if (!time) return error ? <p className="field-error">{error}</p> : <Skeleton rows={3} />;
  const loads = String(time.loadavg ?? "").split(",").map((item) => item.trim());
  return (
    <>
      <div className="load">
        {["1 min", "5 min", "15 min"].map((label, index) => (
          <div key={label}>
            <strong>{loads[index] ?? "–"}</strong>
            <span>{label}</span>
          </div>
        ))}
        <span className="live" title="Refreshes every 5 seconds">
          <i /> Live
        </span>
      </div>
      <Sparkline values={samples} />
      <dl className="kv">
        <dt>Date and time</dt>
        <dd className="mono">{time.datetime}</dd>
        <dt>Uptime</dt>
        <dd>{time.uptime}</dd>
      </dl>
    </>
  );
}

function Sparkline({ values }) {
  const width = 280;
  const height = 48;
  if (values.length < 2) {
    return <div className="spark-empty faint small">Collecting load samples…</div>;
  }
  const max = Math.max(0.5, ...values) * 1.15;
  // Stretch across the card while the first minute of samples comes in.
  const step = width / (values.length - 1);
  const points = values.map((value, index) => [index * step, height - (value / max) * height]);
  const line = points.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
  return (
    <svg className="spark" viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none" role="img" aria-label={`1-minute load over the last ${values.length * 5} seconds, now ${values.at(-1)}`}>
      <polygon points={`${points[0][0]},${height} ${line} ${points.at(-1)[0]},${height}`} className="area" />
      <polyline points={line} className="line" />
    </svg>
  );
}

function InterfacesWidget() {
  const info = use(useRead("/api/diagnostics/system/system_information"));
  const rows = (info?.interfaces ?? []).filter((row) => row.address || row.status);
  const rest = (info?.interfaces ?? []).length - rows.length;
  return (
    <ul className="iflist">
      {rows.map((row) => (
        <li key={row.name}>
          <span className={row.status === "active" ? "dot up" : "dot"} aria-label={row.status || "no carrier"} />
          <strong>{row.name}</strong>
          <span className="mono">{row.address || "no address"}</span>
          <span className="faint">{row.status}</span>
        </li>
      ))}
      {rest > 0 ? <li className="faint small">{rest} more without an address (enc0, pflog0, …)</li> : null}
    </ul>
  );
}

function count(promise) {
  const data = use(promise);
  return Array.isArray(data?.rows) ? data.rows : null;
}

function FirewallWidget() {
  const rules = count(useRead("/api/firewall/filter/search_rule", "POST"));
  const aliases = count(useRead("/api/firewall/alias/search_item", "POST"));
  const nat = count(useRead("/api/firewall/source_nat/search_rule", "POST"));
  const enabled = rules?.filter((rule) => rule.enabled === "1").length ?? 0;
  const tiles = [
    ["Filter rules", rules ? `${enabled} of ${rules.length}` : "–", "enabled", "/ui/firewall/filter"],
    ["Aliases", aliases ? String(aliases.length) : "–", "defined", "/ui/firewall/alias"],
    ["Source NAT", nat ? String(nat.length) : "–", "rules", "/ui/firewall/source_nat"],
  ];
  return (
    <div className="tiles">
      {tiles.map(([label, value, unit, url]) => (
        <a key={label} href={`#${url}`} className="tile">
          <strong>{value}</strong>
          <span>
            {label} {unit}
          </span>
        </a>
      ))}
    </div>
  );
}

function GatewaysWidget() {
  const rows = count(useRead("/api/routing/settings/search_gateway", "POST")) ?? [];
  if (!rows.length) return <p className="faint">No gateways are configured. Add one under System: Gateways: Configuration.</p>;
  return (
    <ul className="iflist">
      {rows.slice(0, 6).map((row) => (
        <li key={row.uuid}>
          <span className={row.disabled === "1" ? "dot" : "dot up"} />
          <strong>{row.name}</strong>
          <span className="mono">{row.gateway || "dynamic"}</span>
          <span className="faint">{row.interface}</span>
        </li>
      ))}
    </ul>
  );
}

function ServicesWidget() {
  const data = use(useRead("/api/core/service/search"));
  const rows = data?.services ?? data?.rows ?? [];
  return (
    <ul className="iflist">
      {rows.map((row) => (
        <li key={row.name}>
          <span className={row.status === "running" ? "dot up" : "dot down"} />
          <strong>{row.name}</strong>
          <span className="faint">{row.status}</span>
        </li>
      ))}
    </ul>
  );
}

function MemoryWidget() {
  const data = use(useRead("/api/diagnostics/system/system_resources"));
  const total = Number(data?.memory?.total) || 0;
  const used = Number(data?.memory?.used) || 0;
  const share = total ? Math.round((used / total) * 100) : 0;
  return (
    <div className="meter">
      <div className="bar" role="meter" aria-valuenow={share} aria-valuemin={0} aria-valuemax={100} aria-label="Memory in use">
        <span style={{ width: `${share}%` }} />
      </div>
      <p>
        <strong>{share}%</strong> <span className="faint">{bytes(used)} of {bytes(total)}</span>
      </p>
    </div>
  );
}

function DiskWidget() {
  const data = use(useRead("/api/diagnostics/system/system_disk"));
  const devices = data?.devices ?? [];
  if (!devices.length) return <p className="faint">No mounted file systems were reported.</p>;
  return (
    <ul className="disks">
      {devices.map((disk) => (
        <li key={`${disk.device}-${disk.mountpoint}`}>
          <span className="mono">{disk.mountpoint}</span>
          <span className="faint small">
            {disk.used} of {disk.blocks} · {disk.type}
          </span>
          <div className="bar" role="meter" aria-valuenow={disk.used_pct} aria-valuemin={0} aria-valuemax={100} aria-label={`${disk.mountpoint} in use`}>
            <span className={disk.used_pct >= 90 ? "warn" : ""} style={{ width: `${disk.used_pct}%` }} />
          </div>
          <strong className="num">{disk.used_pct}%</strong>
        </li>
      ))}
    </ul>
  );
}

// Live in/out for each interface, the same counters as Reporting: Traffic.
function TrafficWidget() {
  const { samples, names, error } = useTrafficRates(2000);
  const active = names.slice(0, 4);
  if (error) return <p className="faint">{error}</p>;
  const make = (direction) =>
    active.map((name, slot) => ({ key: name.key, label: name.label, slot, values: samples.map((s) => [s.t, s.rates[name.key]?.[direction] ?? null]) }));
  return (
    <div className="chart-grid compact">
      <TimeSeriesChart title="In" series={make("in")} format={bits} height={150} />
      <TimeSeriesChart title="Out" series={make("out")} format={bits} height={150} />
    </div>
  );
}

