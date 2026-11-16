// Firewall: Shaper (TrafficShaper/index.volt: pipes, queues, rules) and
// Firewall: Shaper: Status (TrafficShaper/statistics.volt).
import { Fragment, useState, useTransition } from "react";
import { ArrowLeftRight, CircleHelp, Download, LoaderCircle, Plus, RefreshCw, Square, Upload } from "lucide-react";
import { Modal, useToast } from "../../components/ui.jsx";
import { failure, postJson } from "../../lib/api.js";
import { ApplyButton, BootGrid, DirtyBanner, useApi } from "./kit.jsx";
import "./schedule/schedule.css";

const base = "/api/trafficshaper/settings";
const grids = {
  pipes: {
    api: { search: `${base}/search_pipes`, get: `${base}/get_pipe`, set: `${base}/set_pipe`, add: `${base}/add_pipe`, del: `${base}/del_pipe`, toggle: `${base}/toggle_pipe` },
    recordKey: "pipe",
    form: "TrafficShaper/dialogPipe",
    title: "Edit pipe",
    csv: "pipes",
  },
  queues: {
    api: { search: `${base}/search_queues`, get: `${base}/get_queue`, set: `${base}/set_queue`, add: `${base}/add_queue`, del: `${base}/del_queue`, toggle: `${base}/toggle_queue` },
    recordKey: "queue",
    form: "TrafficShaper/dialogQueue",
    title: "Edit queue",
    csv: "queues",
  },
  rules: {
    api: { search: `${base}/search_rules`, get: `${base}/get_rule`, set: `${base}/set_rule`, add: `${base}/add_rule`, del: `${base}/del_rule`, toggle: `${base}/toggle_rule` },
    recordKey: "rule",
    form: "TrafficShaper/dialogRule",
    title: "Edit rule",
  },
};

// index.volt's responseHandler shows source/destination with a "!" when inverted.
function withNot(not, value) {
  return `${not === "1" ? "! " : ""}${value ?? ""}`;
}

/** Import csv (SimpleFileUploadDlg): POST {payload: <file text>} to upload_<kind>. */
function CsvImport({ kind, onDone }) {
  const toast = useToast();
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const [pending, start] = useTransition();
  return (
    <>
      <button type="button" className="icon" title="Import csv" aria-label="Import csv" onClick={() => setOpen(true)}>
        <Upload size={15} />
      </button>
      <a className="icon" title="Export as csv" aria-label="Export as csv" href={`${base}/download_${kind}`} target="_blank" rel="noreferrer">
        <Download size={15} />
      </a>
      {open ? (
        <Modal
          title="Import csv"
          onClose={() => setOpen(false)}
          footer={
            <>
              <div className="grow" />
              <button type="button" className="btn" onClick={() => setOpen(false)}>Close</button>
              <button
                type="button"
                className="btn primary"
                disabled={pending || !text}
                onClick={() =>
                  start(async () => {
                    const data = await postJson(`${base}/upload_${kind}`, { payload: text });
                    if (data?.status === "failed" || data?.errorMessage) toast(failure(data, "Import failed."), "bad");
                    else toast("Imported.");
                    setOpen(false);
                    onDone?.();
                  })
                }
              >
                Import
              </button>
            </>
          }
        >
          <input type="file" accept=".csv,text/csv" onChange={async (event) => setText((await event.target.files?.[0]?.text()) ?? "")} />
        </Modal>
      ) : null}
    </>
  );
}

/** Reset: confirm, then POST flushreload (ipfw flush, shaper reload, ipfw reload). */
function ResetButton() {
  const toast = useToast();
  const [confirm, setConfirm] = useState(false);
  const [pending, start] = useTransition();
  return (
    <>
      <button type="button" className="btn primary" disabled={pending} onClick={() => setConfirm(true)}>
        Reset {pending ? <LoaderCircle size={15} className="spin" /> : null}
      </button>
      {confirm ? (
        <Modal
          title="Flush"
          onClose={() => setConfirm(false)}
          footer={
            <>
              <div className="grow" />
              <button type="button" className="btn" onClick={() => setConfirm(false)}>No</button>
              <button
                type="button"
                className="btn danger"
                onClick={() => {
                  setConfirm(false);
                  start(async () => {
                    const data = await postJson("/api/trafficshaper/service/flushreload", {});
                    if (data?.status === "failed") toast(failure(data, "Reset failed."), "bad");
                  });
                }}
              >
                Yes
              </button>
            </>
          }
        >
          <p>Are you sure you want to flush and reload all? this might have impact on other services using the same technology underneath (such as Captive portal)</p>
        </Modal>
      ) : null}
    </>
  );
}

export function ShaperSettings({ tab = "pipes" }) {
  const [dirty, setDirty] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const active = grids[tab] ? tab : "pipes";
  const ruleFormatters = {
    source: (value, row) => withNot(row.source_not, row["%source"] ?? value),
    destination: (value, row) => withNot(row.destination_not, row["%destination"] ?? value),
  };
  // trafficshaper.volt loads the pipes, queues and rules grids together; the tab only shows one.
  return (
    <>
      {dirty ? <DirtyBanner url="/api/trafficshaper/service/reconfigure" onDone={() => setDirty(false)} /> : null}
      {["pipes", "queues", "rules"].map((name) => {
        const grid = grids[name];
        return (
          <div key={name} hidden={name !== active}>
            <BootGrid
              api={grid.api}
              recordKey={grid.recordKey}
              form={grid.form}
              dialogTitle={grid.title}
              reloadKey={reloadKey}
              onChanged={() => setDirty(true)}
              formatters={name === "rules" ? ruleFormatters : {}}
              columns={name === "rules" ? ruleColumns() : undefined}
              footer={grid.csv ? <CsvImport kind={grid.csv} onDone={() => setReloadKey((v) => v + 1)} /> : null}
            />
          </div>
        );
      })}
      <section className="panel fw-section fw-toolbar">
        <ApplyButton url="/api/trafficshaper/service/reconfigure" dirty={dirty} onDone={() => setDirty(false)} />
        <ResetButton />
      </section>
    </>
  );
}

// Columns as the rule form's grid_view gives them (source_not/destination_not are ignored there).
function ruleColumns() {
  return [
    { id: "enabled", label: "Enabled", formatter: "rowtoggle", width: 70 },
    { id: "sequence", label: "Sequence" },
    { id: "interface", label: "Interface" },
    { id: "proto", label: "Protocol" },
    { id: "source", label: "Source", formatter: "source" },
    { id: "destination", label: "Destination", formatter: "destination" },
    { id: "target", label: "Target" },
    { id: "description", label: "Description" },
  ];
}

// statistics.volt formatSizeUnits
export function sizeUnits(bytes) {
  const value = Number(bytes) || 0;
  if (value >= 1e9) return `${(value / 1e9).toFixed(2)}G`;
  if (value >= 1e6) return `${(value / 1e6).toFixed(2)}M`;
  if (value >= 1e3) return `${(value / 1e3).toFixed(2)}k`;
  if (value >= 1) return value.toFixed(0);
  return "0";
}

/** Per-pipe and per-queue rule totals, as update_stats() sums them. */
export function ruleTotals(items) {
  const pipes = {};
  for (const record of items) {
    const id = String(record.id);
    if (record.type === "pipe") pipes[id] = { pkts: 0, bytes: 0, accessed: "", epoch: 0, queues: {} };
    const rules = record.rules ?? [];
    if (!rules.length) continue;
    const pipeNr = record.type === "queue" ? id.split(".")[0] : null;
    const queueNr = record.type === "queue" ? id.split(".")[1] : null;
    let pkts = 0;
    let bytes = 0;
    let accessed = "";
    let epoch = 0;
    for (const rule of rules) {
      pkts += Number(rule.pkts) || 0;
      bytes += Number(rule.bytes) || 0;
      if ((rule.accessed_epoch ?? 0) > epoch) {
        epoch = rule.accessed_epoch;
        accessed = rule.accessed;
      }
    }
    if (pipeNr && pipes[pipeNr]) {
      const pipe = pipes[pipeNr];
      pipe.pkts += pkts;
      pipe.bytes += bytes;
      if (epoch > pipe.epoch) {
        pipe.epoch = epoch;
        pipe.accessed = accessed;
      }
      if (queueNr) pipe.queues[queueNr] = { pkts, bytes, accessed };
    }
  }
  return pipes;
}

export function ShaperStatus() {
  const { data, loading, reload } = useApi("/api/trafficshaper/service/statistics");
  const [showRules, setShowRules] = useState(false);
  const [showFlows, setShowFlows] = useState(false);
  const items = data?.status === "ok" ? data.items ?? [] : [];
  const totals = ruleTotals(items);
  const totalsFor = (record) => {
    const id = String(record.id);
    if (record.type === "pipe") {
      const pipe = totals[id];
      return pipe ? { pkts: pipe.pkts ? sizeUnits(pipe.pkts) : "", bytes: pipe.bytes ? sizeUnits(pipe.bytes) : "", accessed: pipe.accessed } : {};
    }
    if (record.type === "queue") {
      const [pipeNr, queueNr] = id.split(".");
      const pipe = totals[pipeNr];
      const queue = pipe?.queues?.[queueNr];
      if (!queue) return {};
      const pct = (part, whole) => (whole ? ` [ ${((part / whole) * 100).toFixed(2)} %]` : "");
      return {
        pkts: queue.pkts ? `${sizeUnits(queue.pkts)}${pct(queue.pkts, pipe.pkts)}` : "",
        bytes: queue.bytes ? `${sizeUnits(queue.bytes)}${pct(queue.bytes, pipe.bytes)}` : "",
        accessed: queue.accessed,
      };
    }
    return {};
  };
  return (
    <>
      <nav className="tabs fw-tabs" aria-label="Sections">
        <a href="#activity" aria-current="page" onClick={(event) => event.preventDefault()}>Current Activity</a>
      </nav>
      <section className="panel grid">
        <header className="panel-head">
          <div className="grow" />
          <label className="inline-switch"><input type="checkbox" checked={showRules} onChange={(e) => setShowRules(e.target.checked)} /> Show rules</label>
          <label className="inline-switch"><input type="checkbox" checked={showFlows} onChange={(e) => setShowFlows(e.target.checked)} /> Show active flows</label>
          <button type="button" className="icon" aria-label="Refresh" title="Refresh" onClick={reload}>
            <RefreshCw size={15} className={loading ? "spin" : ""} />
          </button>
        </header>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th style={{ width: 40 }} />
                <th>#</th>
                <th>Description</th>
                <th>Bandwidth</th>
                <th>Packets</th>
                <th>Bytes</th>
                <th>Accessed</th>
              </tr>
            </thead>
            <tbody>
              {loading && !data ? (
                <tr><td colSpan={7}><LoaderCircle size={14} className="spin" /> Loading</td></tr>
              ) : null}
              {items.map((record) => {
                const sums = totalsFor(record);
                return (
                  <Fragment key={record.id}>
                    <tr className={record.type === "pipe" ? "fw-pipe-row" : "fw-queue-row"} data-uuid={record.uuid}>
                      <td>{record.type === "pipe" ? <Square size={14} /> : record.type === "queue" ? <Plus size={14} /> : <CircleHelp size={14} />}</td>
                      <td className="fw-mono">{record.id}</td>
                      <td>{record.description}</td>
                      <td>
                        {record.type === "pipe" ? (
                          <>
                            {record.bw}
                            {record.delay !== undefined && String(record.delay) !== "0" ? <span className="fw-muted" title={`Delay  (ms): ${record.delay}`}> ⓘ</span> : null}
                          </>
                        ) : record.type === "queue" ? (
                          <>
                            {record.weight} <span className="fw-muted" title={record.queue_params}>ⓘ</span>
                          </>
                        ) : null}
                      </td>
                      <td>{sums.pkts}</td>
                      <td>{sums.bytes}</td>
                      <td>{sums.accessed}</td>
                    </tr>
                    {showFlows && record.flows?.length ? (
                      <tr className="fw-flows-row">
                        <td colSpan={3} />
                        <td colSpan={4}>
                          <table className="fw-subtable">
                            <thead>
                              <tr><th colSpan={7}>Current Activity</th></tr>
                              <tr><th>Proto</th><th>Source</th><th>Destination</th><th>Pkt</th><th>Bytes</th><th>Drop Pkt</th><th>Drop Bytes</th></tr>
                            </thead>
                            <tbody>
                              {record.flows.map((flow, index) => (
                                <tr key={index}>
                                  <td>{flow.Prot}</td>
                                  <td className="fw-mono">{flow.Source}</td>
                                  <td className="fw-mono">{flow.Destination}</td>
                                  <td>{sizeUnits(flow.pkt)}</td>
                                  <td>{sizeUnits(flow.bytes)}</td>
                                  <td>{sizeUnits(flow.drop_pkt)}</td>
                                  <td>{sizeUnits(flow.drop_bytes)}</td>
                                </tr>
                              ))}
                            </tbody>
                          </table>
                        </td>
                      </tr>
                    ) : null}
                    {showRules
                      ? (record.rules ?? []).map((rule, index) => (
                          <tr key={`${record.id}-r${index}`} className="fw-rule-row">
                            <td><ArrowLeftRight size={14} /></td>
                            <td />
                            <td>{rule.description}</td>
                            <td />
                            <td>{sizeUnits(rule.pkts)}</td>
                            <td>{sizeUnits(rule.bytes)}</td>
                            <td>{rule.accessed}</td>
                          </tr>
                        ))
                      : null}
                  </Fragment>
                );
              })}
              {!loading && data && data.status !== "ok" ? (
                <tr><td colSpan={7} className="empty">The shaper statistics could not be read ({String(data.status ?? "failed")}).</td></tr>
              ) : null}
            </tbody>
            <tfoot>
              <tr><td colSpan={7}><strong>Legend</strong></td></tr>
              <tr><td><Square size={14} /></td><td>Pipe</td><td colSpan={5} /></tr>
              <tr><td><Plus size={14} /></td><td>Queue</td><td colSpan={5} /></tr>
              <tr><td><ArrowLeftRight size={14} /></td><td>Rule</td><td colSpan={5} /></tr>
            </tfoot>
          </table>
        </div>
      </section>
    </>
  );
}

export const pages = {
  "/ui/trafficshaper#pipes": { feature: null, parts: [{ type: "fwShaper", tab: "pipes" }] },
  "/ui/trafficshaper#queues": { feature: null, parts: [{ type: "fwShaper", tab: "queues" }] },
  "/ui/trafficshaper#rules": { feature: null, parts: [{ type: "fwShaper", tab: "rules" }] },
  "/ui/trafficshaper/service/statistics": { feature: null, parts: [{ type: "fwShaperStatus" }] },
};

export const parts = {
  fwShaper: ShaperSettings,
  fwShaperStatus: ShaperStatus,
};
