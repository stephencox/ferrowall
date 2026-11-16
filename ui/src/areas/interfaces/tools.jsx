// Interfaces: Diagnostics tools (26.7 volt pages): Ping (+ Jobs), Trace Route,
// DNS Lookup, Port Probe, Packet Capture (+ Jobs, viewer, download).
import { useEffect, useState } from "react";
import { ChevronRight, CircleStop, CloudDownload, File, FileText, LoaderCircle, Play, Square, X } from "lucide-react";
import { Modal } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { MvcForm } from "./MvcForm.jsx";
import { MvcGrid } from "./MvcGrid.jsx";

function Tabs({ tabs, current, onChange }) {
  return (
    <nav className="tabs" aria-label="Page sections">
      {tabs.map(([id, label]) => (
        <a key={id} href={`#${id}`} aria-current={current === id ? "page" : undefined} onClick={(event) => { event.preventDefault(); onChange(id); }}>
          {label}
        </a>
      ))}
    </nav>
  );
}

const statusIcon = (column, row) => (row.status === "running" ? <LoaderCircle size={15} className="spin" aria-label="running" /> : <CircleStop size={15} aria-label="stopped" />);

function jobCommands(base, extra) {
  return (row, reload) => {
    const call = async (action) => {
      await postJson(`${base}/${action}/${row.id}`);
      reload();
    };
    return (
      <span className="ifc-cmds">
        <button type="button" className="icon" title="remove" aria-label="remove" onClick={() => call("remove")}><X size={15} /></button>
        {row.status === "stopped" ? <button type="button" className="icon" title="(re)start" aria-label="(re)start" onClick={() => call("start")}><Play size={15} /></button> : null}
        {row.status === "running" ? <button type="button" className="icon" title="stop" aria-label="stop" onClick={() => call("stop")}><Square size={15} /></button> : null}
        {extra?.(row)}
      </span>
    );
  };
}

const pingColumns = [
  { id: "status", label: "", visible: true, formatter: "status", width: "2em" },
  { id: "id", label: "ID", visible: false },
  { id: "description", label: "Description", visible: true },
  { id: "hostname", label: "Hostname", visible: true },
  { id: "source_address", label: "Source", visible: true },
  { id: "send", label: "Send", visible: true, width: "6em" },
  { id: "received", label: "Received", visible: true, width: "6em" },
  { id: "min", label: "Min", visible: true, width: "6em" },
  { id: "max", label: "Max", visible: true, width: "6em" },
  { id: "avg", label: "Avg", visible: true, width: "6em" },
  { id: "loss", label: "loss", visible: true, width: "6em" },
  { id: "last_error", label: "Error", visible: true },
];

export function Ping() {
  const [tab, setTab] = useState("ping");
  return (
    <>
      <Tabs tabs={[["ping", "Ping"], ["ping_jobs", "Jobs"]]} current={tab} onChange={setTab} />
      {tab === "ping" ? (
        <MvcForm
          spec={{
            form: "Diagnostics/ping",
            get: "/api/diagnostics/ping/get",
            set: "/api/diagnostics/ping/set",
            root: "ping",
            title: "Ping",
            submit: {
              label: "Start",
              handle: async (data) => {
                await postJson(`/api/diagnostics/ping/start/${data.uuid}`);
                setTab("ping_jobs");
              },
            },
          }}
        />
      ) : (
        <MvcGrid
          spec={{
            search: "/api/diagnostics/ping/search_jobs",
            columns: pingColumns,
            title: "Jobs",
            readOnly: true,
            formatters: { status: statusIcon },
            rowKey: (row) => row.id,
            rowCommands: jobCommands("/api/diagnostics/ping"),
          }}
        />
      )}
    </>
  );
}

function ResultPanel({ title, children }) {
  return (
    <section className="panel">
      <header className="panel-head"><h2>{title}</h2></header>
      {children}
    </section>
  );
}

export function Traceroute() {
  const [result, setResult] = useState(null);
  return (
    <>
      <MvcForm
        spec={{
          form: "Diagnostics/traceroute",
          get: "/api/diagnostics/traceroute/get",
          set: "/api/diagnostics/traceroute/set",
          root: "traceroute",
          title: "Trace Route",
          submit: { label: "Start", handle: async (data) => setResult(data.response ?? {}) },
        }}
      />
      {result ? (
        <ResultPanel title="Response">
          <div className="table-wrap">
            <table>
              <thead>
                <tr><th colSpan={5}><ChevronRight size={13} /> {result.notice ?? ""}</th></tr>
                <tr><th>TTL</th><th>AS#</th><th>Host</th><th>Address</th><th>Probes</th></tr>
              </thead>
              <tbody>
                {(result.rows ?? []).map((row, index) => (
                  <tr key={index}><td>{row.ttl}</td><td>{row.AS}</td><td>{row.host}</td><td className="mono">{row.address}</td><td>{row.probes}</td></tr>
                ))}
                {result.error ? <tr><td colSpan={5}><ChevronRight size={13} /> {result.error}</td></tr> : null}
              </tbody>
            </table>
          </div>
        </ResultPanel>
      ) : null}
    </>
  );
}

export function DnsLookup() {
  const [result, setResult] = useState(null);
  const [failure, setFailure] = useState(null);
  return (
    <>
      <MvcForm
        spec={{
          form: "Diagnostics/dns_diagnostics",
          get: "/api/diagnostics/dns_diagnostics/get",
          set: "/api/diagnostics/dns_diagnostics/set",
          root: "dns",
          title: "DNS Lookup",
          submit: {
            label: "Start",
            handle: async (data) => {
              if (data.response?.error_message !== undefined) setFailure(data.response.error_message);
              else setResult(data.response ?? {});
            },
          },
        }}
      />
      {result ? (
        <ResultPanel title="Response">
          <div className="table-wrap">
            <table>
              <thead><tr><th>Type</th><th>Answer</th><th>Server</th><th>Query time</th></tr></thead>
              <tbody>
                {Object.entries(result).map(([qtype, entry]) => (
                  <tr key={qtype}>
                    <td>{qtype}</td>
                    <td className="mono">{(entry?.answers ?? []).map((answer, index) => <div key={index}>{answer}</div>)}</td>
                    <td className="mono">{entry?.server}</td>
                    <td>{entry?.query_time}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </ResultPanel>
      ) : null}
      {failure !== null ? (
        <Modal title="Query failure" onClose={() => setFailure(null)} footer={<><div className="grow" /><button type="button" className="btn" onClick={() => setFailure(null)}>Close</button></>}>
          <p>{String(failure)}</p>
        </Modal>
      ) : null}
    </>
  );
}

export function PortProbe() {
  const [result, setResult] = useState(null);
  return (
    <>
      <div className="notice warn">
        <p>
          This page allows you to perform a simple TCP connection test to determine if a host is up and accepting connections on a given port. This test does not
          function for UDP since there is no way to reliably determine if a UDP port accepts connections in this manner.
          <br />
          No data is transmitted to the remote host during this test, it will only attempt to open a connection and optionally display the data sent back from the
          server.
        </p>
      </div>
      <MvcForm
        spec={{
          form: "Diagnostics/portprobe",
          get: "/api/diagnostics/portprobe/get",
          set: "/api/diagnostics/portprobe/set",
          root: "portprobe",
          title: "Port Probe",
          submit: { label: "Apply", handle: async (data) => setResult(data.response ?? {}) },
        }}
      />
      {result ? (
        <ResultPanel title="Response">
          <p><ChevronRight size={13} /> {result.message ?? ""}</p>
          {result.payload ? <pre className="ifc-output">{result.payload}</pre> : null}
        </ResultPanel>
      ) : null}
    </>
  );
}

function CaptureView({ id, detail, onClose }) {
  const [data, setData] = useState(null);
  useEffect(() => {
    getJson(`/api/diagnostics/packet_capture/view/${id}/${detail}`).then((result) => setData(result ?? {})).catch(() => setData({}));
  }, [id, detail]);
  const rows = [];
  for (const [intf, entry] of Object.entries(data?.interfaces ?? {})) {
    for (const line of entry.rows ?? []) rows.push({ intf, name: entry.name, line });
  }
  return (
    <Modal title="View capture" wide onClose={onClose} footer={<><div className="grow" /><button type="button" className="btn" onClick={onClose}>Close</button></>}>
      {data === null ? <LoaderCircle className="spin" /> : (
        <div className="table-wrap">
          <table>
            <thead><tr><th>Interface</th><th>Timestamp</th><th>SRC</th><th>DST</th><th>output</th></tr></thead>
            <tbody>
              {rows.map(({ intf, name, line }, index) => (
                <tr key={index}>
                  <td>{name}<br /><small>{intf}</small></td>
                  <td className="mono">{String(line.timestamp ?? "").replace("T", " ")}</td>
                  <td className="mono">{line.esrc}</td>
                  <td className="mono">{line.edst}</td>
                  <td><code style={{ whiteSpace: "pre-wrap", wordBreak: "break-word" }}>{line.raw}</code></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Modal>
  );
}

export function PacketCapture() {
  const [tab, setTab] = useState("capture");
  const [view, setView] = useState(null);
  return (
    <>
      <Tabs tabs={[["capture", "Capture"], ["capture_jobs", "Jobs"]]} current={tab} onChange={setTab} />
      {tab === "capture" ? (
        <MvcForm
          spec={{
            form: "Diagnostics/packetcapture",
            get: "/api/diagnostics/packet_capture/get",
            set: "/api/diagnostics/packet_capture/set",
            root: "packetcapture",
            title: "Packet Capture",
            submit: {
              label: "Start",
              handle: async (data) => {
                await postJson(`/api/diagnostics/packet_capture/start/${data.uuid}`);
                setTab("capture_jobs");
              },
            },
          }}
        />
      ) : (
        <MvcGrid
          spec={{
            search: "/api/diagnostics/packet_capture/search_jobs",
            columns: [
              { id: "status", label: "", visible: true, formatter: "status", width: "2em" },
              { id: "id", label: "ID", visible: false },
              { id: "description", label: "Description", visible: true },
            ],
            title: "Jobs",
            readOnly: true,
            formatters: { status: statusIcon },
            rowKey: (row) => row.id,
            rowCommands: jobCommands("/api/diagnostics/packet_capture", (row) => (
              <>
                <a className="icon" title="download capture" aria-label="download capture" href={`/api/diagnostics/packet_capture/download/${row.id}`}><CloudDownload size={15} /></a>
                <button type="button" className="icon" title="view capture (high detail)" aria-label="view capture (high detail)" onClick={() => setView({ id: row.id, detail: "high" })}><File size={15} /></button>
                <button type="button" className="icon" title="view capture (medium detail)" aria-label="view capture (medium detail)" onClick={() => setView({ id: row.id, detail: "medium" })}><FileText size={15} /></button>
                <button type="button" className="icon" title="view capture" aria-label="view capture" onClick={() => setView({ id: row.id, detail: "normal" })}><File size={15} /></button>
              </>
            )),
          }}
        />
      )}
      {view ? <CaptureView {...view} onClose={() => setView(null)} /> : null}
    </>
  );
}
