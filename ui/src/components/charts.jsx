// Small SVG charts in the dataviz house style: thin marks, recessive grid,
// crosshair tooltip, legend always present for 2+ series, a table view as the
// contrast relief for the light palette, and drag-to-zoom on time series.
import { useEffect, useMemo, useRef, useState } from "react";
import { RotateCcw, Table2 } from "lucide-react";

// Categorical order from the validated reference palette (light / dark steps
// live in styles.css as --series-N). Color follows the entity: callers pass a
// stable slot per series, never the rank.
export const slotColor = (slot) => `var(--series-${(slot % 8) + 1})`;

export function useWidth(ref) {
  const [width, setWidth] = useState(600);
  useEffect(() => {
    if (!ref.current) return undefined;
    const observer = new ResizeObserver(([entry]) => setWidth(Math.max(240, Math.floor(entry.contentRect.width))));
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, [ref]);
  return width;
}

// ---- number + time formatting ----
const PREFIX = ["", "k", "M", "G", "T"];
export function si(value, unit = "", base = 1000) {
  if (value == null || !Number.isFinite(value)) return "–";
  let n = Math.abs(value);
  let i = 0;
  while (n >= base && i < PREFIX.length - 1) {
    n /= base;
    i += 1;
  }
  const digits = n >= 100 || i === 0 ? 0 : n >= 10 ? 1 : 2;
  const text = (value < 0 ? -n : n).toFixed(i === 0 && n < 10 && n % 1 ? 2 : digits);
  return `${text} ${PREFIX[i]}${unit}`.trim();
}
export const bits = (value) => si(value, "b/s");
export const bytes = (value) => si(value, "B", 1024);

function niceStep(raw) {
  const power = 10 ** Math.floor(Math.log10(raw || 1));
  const n = raw / power;
  return (n <= 1 ? 1 : n <= 2 ? 2 : n <= 2.5 ? 2.5 : n <= 5 ? 5 : 10) * power;
}

const TIME_STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200, 86400, 172800, 604800].map((s) => s * 1000);
const pad = (n) => String(n).padStart(2, "0");
function timeLabel(t, step) {
  const d = new Date(t);
  if (step >= 86400000) return d.toLocaleDateString(undefined, { day: "numeric", month: "short" });
  const hm = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  return step < 60000 ? `${hm}:${pad(d.getSeconds())}` : hm;
}
export function fullTime(t) {
  const d = new Date(t);
  return `${d.toLocaleDateString(undefined, { day: "numeric", month: "short" })} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

/**
 * series: [{ key, label, slot, values: [[ms, number|null], ...] }]
 * Values of all series share timestamps (RRD sets and polled samples do).
 */
export function TimeSeriesChart({ series, format = (v) => si(v), height = 240, stacked = false, zoomable = false, title, empty = "Waiting for samples…", area = true }) {
  const box = useRef(null);
  const width = useWidth(box);
  const [hidden, setHidden] = useState(() => new Set());
  const [hover, setHover] = useState(null);
  const [zoom, setZoom] = useState(null);
  const [brush, setBrush] = useState(null);
  const [table, setTable] = useState(false);

  const visible = series.filter((s) => !hidden.has(s.key));
  const margin = { top: 10, right: series.length <= 4 && series.length > 1 ? 74 : 14, bottom: 26, left: 62 };
  const plotW = width - margin.left - margin.right;
  const plotH = height - margin.top - margin.bottom;

  const model = useMemo(() => {
    const times = (series[0]?.values ?? []).map(([t]) => t);
    let lo = zoom?.[0] ?? times[0];
    let hi = zoom?.[1] ?? times.at(-1);
    const idx = times.map((t, i) => [t, i]).filter(([t]) => t >= lo && t <= hi).map(([, i]) => i);
    const stacks = new Map();
    const running = new Array(times.length).fill(0);
    for (const s of visible) {
      const tops = s.values.map(([, v], i) => {
        if (v == null || !Number.isFinite(v)) return null;
        if (!stacked) return v;
        running[i] += v;
        return running[i];
      });
      stacks.set(s.key, tops);
    }
    let max = 0;
    let min = 0;
    for (const tops of stacks.values()) for (const i of idx) if (tops[i] != null) {
      max = Math.max(max, tops[i]);
      min = Math.min(min, tops[i]);
    }
    if (max === min) max = min + 1;
    const step = niceStep((max - min) / 4);
    const yMax = Math.ceil(max / step) * step;
    const yMin = Math.floor(min / step) * step;
    if (lo === hi) hi = lo + 1000;
    return { times, idx, stacks, lo, hi, yMax, yMin, step };
  }, [series, visible.map((s) => s.key).join(), stacked, zoom]);

  const { times, idx, stacks, lo, hi, yMax, yMin, step } = model;
  const x = (t) => margin.left + ((t - lo) / (hi - lo)) * plotW;
  const y = (v) => margin.top + plotH - ((v - yMin) / (yMax - yMin)) * plotH;

  const yTicks = [];
  for (let v = yMin; v <= yMax + step / 2; v += step) yTicks.push(v);
  const span = hi - lo;
  const tStep = TIME_STEPS.find((s) => span / s <= Math.max(2, Math.floor(plotW / 90))) ?? TIME_STEPS.at(-1);
  const xTicks = [];
  for (let t = Math.ceil(lo / tStep) * tStep; t <= hi; t += tStep) xTicks.push(t);

  function path(key, close) {
    const tops = stacks.get(key);
    let d = "";
    let open = false;
    let first = null;
    let last = null;
    for (const i of idx) {
      const v = tops[i];
      if (v == null) {
        open = false;
        continue;
      }
      d += `${open ? "L" : "M"}${x(times[i]).toFixed(1)},${y(v).toFixed(1)}`;
      if (first == null) first = i;
      last = i;
      open = true;
    }
    if (!close || first == null) return d;
    // Area down to the series below (stacked) or the baseline.
    const order = visible.map((s) => s.key);
    const below = stacked ? stacks.get(order[order.indexOf(key) - 1]) : null;
    let back = "";
    for (const i of [...idx].reverse()) {
      if (i > last || i < first) continue;
      back += `L${x(times[i]).toFixed(1)},${y(below?.[i] ?? Math.max(0, yMin)).toFixed(1)}`;
    }
    return `${d}${back}Z`;
  }

  function pointerAt(event) {
    const rect = event.currentTarget.getBoundingClientRect();
    const px = event.clientX - rect.left;
    const t = lo + ((px - margin.left) / plotW) * (hi - lo);
    let best = idx[0];
    for (const i of idx) if (Math.abs(times[i] - t) < Math.abs(times[best] - t)) best = i;
    return { px: Math.max(margin.left, Math.min(margin.left + plotW, px)), i: best };
  }

  const hasData = idx.length > 1 && visible.length;
  const end = idx.at(-1);

  return (
    <figure className="chart" ref={box}>
      <figcaption className="chart-head">
        {title ? <span className="chart-title">{title}</span> : null}
        {series.length > 1 ? (
          <span className="legend" role="group" aria-label="Series">
            {series.map((s) => (
              <button
                key={s.key}
                type="button"
                className={hidden.has(s.key) ? "legend-item off" : "legend-item"}
                aria-pressed={!hidden.has(s.key)}
                onClick={() => setHidden((current) => {
                  const next = new Set(current);
                  next.has(s.key) ? next.delete(s.key) : next.add(s.key);
                  return next;
                })}
              >
                <i style={{ background: slotColor(s.slot) }} />
                {s.label}
              </button>
            ))}
          </span>
        ) : null}
        <span className="grow" />
        {zoom ? (
          <button type="button" className="btn small" onClick={() => setZoom(null)}>
            <RotateCcw size={13} /> Reset zoom
          </button>
        ) : null}
        <button type="button" className={table ? "icon on" : "icon"} aria-pressed={table} title="Show as table" aria-label="Show as table" onClick={() => setTable(!table)}>
          <Table2 size={15} />
        </button>
      </figcaption>
      {table ? (
        <ChartTable series={visible} idx={idx} times={times} format={format} />
      ) : (
        <div className="plot">
        <svg
          width={width}
          height={height}
          role="img"
          aria-label={`${title ?? "Chart"}: ${visible.map((s) => `${s.label} ${format(s.values[end]?.[1])}`).join(", ")}`}
          onPointerMove={(event) => {
            if (!hasData) return;
            const at = pointerAt(event);
            setHover(at);
            if (brush) setBrush({ ...brush, x1: at.px });
          }}
          onPointerLeave={() => {
            setHover(null);
            setBrush(null);
          }}
          onPointerDown={(event) => {
            if (!zoomable || !hasData) return;
            const at = pointerAt(event);
            setBrush({ x0: at.px, x1: at.px });
          }}
          onPointerUp={() => {
            if (!brush) return;
            const [a, b] = [brush.x0, brush.x1].sort((p, q) => p - q);
            if (b - a > 8) {
              const toT = (px) => lo + ((px - margin.left) / plotW) * (hi - lo);
              setZoom([toT(a), toT(b)]);
            }
            setBrush(null);
          }}
          style={{ touchAction: zoomable ? "none" : "auto", cursor: zoomable ? "crosshair" : "default" }}
        >
          {yTicks.map((v) => (
            <g key={v}>
              <line className="grid" x1={margin.left} x2={margin.left + plotW} y1={y(v)} y2={y(v)} />
              <text className="tick" x={margin.left - 8} y={y(v)} dy="0.32em" textAnchor="end">
                {format(v)}
              </text>
            </g>
          ))}
          {xTicks.map((t) => (
            <text key={t} className="tick" x={x(t)} y={height - 6} textAnchor="middle">
              {timeLabel(t, tStep)}
            </text>
          ))}
          <line className="axis" x1={margin.left} x2={margin.left + plotW} y1={y(Math.max(0, yMin))} y2={y(Math.max(0, yMin))} />
          {hasData ? (
            <>
              {(area && visible.length === 1) || stacked
                ? visible.map((s) => <path key={`a${s.key}`} d={path(s.key, true)} fill={slotColor(s.slot)} className={stacked ? "area stacked" : "area"} />)
                : null}
              {visible.map((s) => (
                <path key={s.key} d={path(s.key)} stroke={slotColor(s.slot)} className="line" />
              ))}
              {series.length > 1 && series.length <= 4 ? endLabels(visible, stacks, end, y).map((label) => (
                <text key={`l${label.key}`} className="end-label" x={margin.left + plotW + 6} y={label.y} dy="0.32em">
                  {label.text}
                </text>
              )) : null}
            </>
          ) : (
            <text className="tick" x={margin.left + plotW / 2} y={margin.top + plotH / 2} textAnchor="middle">
              {empty}
            </text>
          )}
          {brush ? <rect className="brush" x={Math.min(brush.x0, brush.x1)} y={margin.top} width={Math.abs(brush.x1 - brush.x0)} height={plotH} /> : null}
          {hover && hasData && !brush ? (
            <g>
              <line className="crosshair" x1={x(times[hover.i])} x2={x(times[hover.i])} y1={margin.top} y2={margin.top + plotH} />
              {visible.map((s) => {
                const v = stacks.get(s.key)[hover.i];
                return v == null ? null : <circle key={s.key} cx={x(times[hover.i])} cy={y(v)} r={4} fill={slotColor(s.slot)} className="dot-ring" />;
              })}
            </g>
          ) : null}
        </svg>
        {hover && hasData && !brush ? (
        <div className="chart-tip" style={{ left: x(times[hover.i]) > width - 220 ? x(times[hover.i]) - 192 : x(times[hover.i]) + 12, top: margin.top }}>
          <strong>{fullTime(times[hover.i])}</strong>
          {visible.map((s) => (
            <span key={s.key}>
              <i style={{ background: slotColor(s.slot) }} />
              {s.label}
              <b>{format(s.values[hover.i]?.[1])}</b>
            </span>
          ))}
        </div>
        ) : null}
        </div>
      )}
    </figure>
  );
}

// Direct labels at the line ends, nudged apart so close values stay legible.
function endLabels(visible, stacks, end, y) {
  const labels = visible
    .map((s) => ({ key: s.key, text: s.label, v: stacks.get(s.key)[end] }))
    .filter((label) => label.v != null)
    .map((label) => ({ ...label, y: y(label.v) }))
    .sort((a, b) => a.y - b.y);
  for (let i = 1; i < labels.length; i += 1) {
    if (labels[i].y - labels[i - 1].y < 13) labels[i].y = labels[i - 1].y + 13;
  }
  return labels;
}

function ChartTable({ series, idx, times, format }) {
  const rows = idx.slice(-60).reverse();
  return (
    <div className="table-wrap chart-table">
      <table>
        <thead>
          <tr>
            <th>Time</th>
            {series.map((s) => (
              <th key={s.key}>{s.label}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((i) => (
            <tr key={times[i]}>
              <td className="mono">{fullTime(times[i])}</td>
              {series.map((s) => (
                <td key={s.key} className="num">{format(s.values[i]?.[1])}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      {idx.length > 60 ? <p className="faint small">Latest 60 of {idx.length} points.</p> : null}
    </div>
  );
}

/** Ranked horizontal bars for one measure (a single series, so one hue). */
export function BarList({ rows, format = (v) => String(v), label = "Label" }) {
  const [hover, setHover] = useState(null);
  const total = rows.reduce((sum, row) => sum + row.value, 0);
  const max = Math.max(1, ...rows.map((row) => row.value));
  if (!rows.length) return <p className="faint empty-line">No log entries to count yet.</p>;
  return (
    <table className="barlist">
      <thead>
        <tr>
          <th>{label}</th>
          <th className="num">Entries</th>
          <th className="num">Share</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row, index) => (
          <tr key={row.label} onPointerEnter={() => setHover(index)} onPointerLeave={() => setHover(null)} className={hover === index ? "on" : ""}>
            <td>
              <span className="bar-label">{row.label}</span>
              <span className="bar-track" aria-hidden="true">
                <span className="bar-fill" style={{ width: `${(row.value / max) * 100}%` }} />
              </span>
            </td>
            <td className="num">{format(row.value)}</td>
            <td className="num faint">{total ? `${((row.value / total) * 100).toFixed(1)}%` : "–"}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
