// Interfaces: Diagnostics ARP Table, NDP Table, Netstat (tree view) and
// Virtual IPs: Status (Addresses / pfSync nodes) as the 26.7 volt pages.
import { useEffect, useState, useTransition } from "react";
import { Check, Info, Play, RefreshCw, Search, Trash2, X } from "lucide-react";
import { Skeleton, Switch, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { Confirm } from "./lib.jsx";
import { MvcGrid } from "./MvcGrid.jsx";

const col = (id, label, extra = {}) => ({ id, label, visible: true, type: "string", ...extra });

export function ArpTable() {
  const toast = useToast();
  const [resolve, setResolve] = useState(false);
  const [version, setVersion] = useState(0);
  const [confirm, setConfirm] = useState(false);
  return (
    <>
      <MvcGrid
        key={`${resolve}-${version}`}
        spec={{
          search: "/api/diagnostics/interface/search_arp",
          title: "ARP Table",
          readOnly: true,
          rowKey: (row, index) => `${row.ip}-${row.mac}-${index}`,
          requestExtra: () => ({ resolve: resolve ? "yes" : "no" }),
          columns: [
            col("ip", "IP"),
            col("mac", "MAC"),
            col("manufacturer", "Manufacturer"),
            col("intf", "Interface"),
            col("intf_description", "Interface name"),
            col("hostname", "Hostname"),
          ],
          footer: <span className="faint small">NOTE: Local IPv6 peers use NDP instead of ARP.</span>,
        }}
      />
      <section className="panel">
        <div className="ifc-row-actions">
          <Switch checked={resolve} label="Name resolution" onChange={setResolve} />
          <div>
            <strong>Name resolution</strong>
            <p className="faint small">Enable this to attempt to resolve names when displaying the tables. By enabling name resolution, the query may take longer.</p>
          </div>
          <div className="grow" />
          <button type="button" className="btn danger" onClick={() => setConfirm(true)}>Flush <Trash2 size={15} /></button>
          <button type="button" className="btn" onClick={() => setVersion((value) => value + 1)}>Refresh <RefreshCw size={15} /></button>
        </div>
      </section>
      {confirm ? (
        <Confirm
          title="Flush ARP Table"
          message="Flush the ARP cache manually, in case your ARP cache contains invalid data."
          action="Flush ARP Table"
          onYes={async () => {
            const data = await postJson("/api/diagnostics/interface/flush_arp");
            if (data?.errorMessage) toast(failure(data), "bad");
            setVersion((value) => value + 1);
          }}
          onClose={() => setConfirm(false)}
        />
      ) : null}
    </>
  );
}

export function NdpTable() {
  const [version, setVersion] = useState(0);
  return (
    <>
      <MvcGrid
        key={version}
        spec={{
          search: "/api/diagnostics/interface/search_ndp",
          title: "NDP Table",
          readOnly: true,
          rowKey: (row, index) => `${row.ip}-${index}`,
          columns: [col("ip", "IPv6"), col("mac", "MAC"), col("manufacturer", "Manufacturer"), col("intf", "Interface"), col("intf_description", "Interface name")],
        }}
      />
      <div className="ifc-row-actions">
        <div className="grow" />
        <button type="button" className="btn" onClick={() => setVersion((value) => value + 1)}>Refresh <RefreshCw size={15} /></button>
      </div>
    </>
  );
}

/** opnsense-treeview: nested objects as collapsible nodes, with a live search. */
function Tree({ data, filter }) {
  const needle = filter.trim().toLowerCase();
  const matches = (key, value) => {
    if (!needle) return true;
    if (String(key).toLowerCase().includes(needle)) return true;
    if (value !== null && typeof value === "object") return Object.entries(value).some(([k, v]) => matches(k, v));
    return String(value).toLowerCase().includes(needle);
  };
  const render = (value, depth) =>
    Object.entries(value ?? {})
      .filter(([key, item]) => matches(key, item))
      .map(([key, item]) =>
        item !== null && typeof item === "object" ? (
          <details key={key} open={depth < 1 || Boolean(needle)}>
            <summary>{key}</summary>
            {render(item, depth + 1)}
          </details>
        ) : (
          <div key={key} className="ifc-leaf"><b>{key}</b><span className="mono">{String(item)}</span></div>
        ),
      );
  if (data === null || data === undefined || typeof data !== "object") return <p className="faint">No data.</p>;
  return <div className="ifc-tree">{render(data, 0)}</div>;
}

const NETSTAT_TABS = [
  ["bpf", "Bpf", "/api/diagnostics/interface/get_bpf_statistics"],
  ["interfaces", "Interfaces", "/api/diagnostics/interface/get_interface_statistics"],
  ["memory", "Memory", "/api/diagnostics/interface/get_memory_statistics"],
  ["netisr", "Netisr", "/api/diagnostics/interface/get_netisr_statistics"],
  ["protocol", "Protocol", "/api/diagnostics/interface/get_protocol_statistics"],
  ["sockets", "Sockets", "/api/diagnostics/interface/get_socket_statistics"],
];

export function Netstat() {
  const [tab, setTab] = useState("interfaces");
  const [data, setData] = useState(null);
  const [filter, setFilter] = useState("");
  const [version, setVersion] = useState(0);
  const endpoint = NETSTAT_TABS.find(([id]) => id === tab)[2];
  useEffect(() => {
    let live = true;
    setData(null);
    getJson(endpoint).then((result) => live && setData(result ?? {})).catch((error) => live && setData({ errorMessage: String(error.message || error) }));
    return () => {
      live = false;
    };
  }, [endpoint, version]);
  return (
    <>
      <nav className="tabs" aria-label="Page sections">
        {NETSTAT_TABS.map(([id, label]) => (
          <a key={id} href={`#${id}`} aria-current={tab === id ? "page" : undefined} onClick={(event) => { event.preventDefault(); if (tab === id) setVersion((value) => value + 1); else setTab(id); }}>
            {label} {tab === id ? <RefreshCw size={12} /> : null}
          </a>
        ))}
      </nav>
      <section className="panel">
        <header className="panel-head">
          <h2>{NETSTAT_TABS.find(([id]) => id === tab)[1]}</h2>
          <div className="grow" />
          <label className="search-box">
            <Search size={15} />
            <input value={filter} placeholder="Search" aria-label="Search" onChange={(event) => setFilter(event.target.value)} />
          </label>
        </header>
        {data === null ? <Skeleton rows={8} /> : data?.errorMessage ? <div className="notice bad"><p>{data.errorMessage}</p></div> : <Tree data={data} filter={filter} />}
      </section>
    </>
  );
}

function CarpStatus({ carp, reload }) {
  const toast = useToast();
  const [pending, start] = useTransition();
  if (!carp || typeof carp !== "object" || Array.isArray(carp)) return null;
  const act = (status) =>
    start(async () => {
      const data = await postJson(`/api/diagnostics/interface/carp_status/${status}`);
      if (data?.message === "error" || data?.errorMessage) toast(failure(data, "Error changing status"), "bad");
      reload();
    });
  const allowed = String(carp.allow) !== "0";
  const maintenance = String(carp.maintenancemode) === "1";
  return (
    <section className="panel">
      {carp.status_msg ? <div className="notice warn"><p>{carp.status_msg}</p></div> : null}
      <dl className="ifc-kv">
        <dt>Carp allowed</dt>
        <dd>
          {allowed ? <Check size={15} /> : <X size={15} />}{" "}
          {allowed ? (
            <button type="button" className="btn primary" disabled={pending} onClick={() => act("disable")}>Temporarily Disable CARP</button>
          ) : (
            <button type="button" className="btn primary" disabled={pending} onClick={() => act("enable")}>Enable CARP</button>
          )}
        </dd>
        <dt>Persistent maintenance mode</dt>
        <dd>
          {maintenance ? <Check size={15} /> : null}{" "}
          <button type="button" className="btn primary" disabled={pending} onClick={() => act("maintenance")}>
            {maintenance ? "Leave Persistent CARP Maintenance Mode" : "Enter Persistent CARP Maintenance Mode"}
          </button>
        </dd>
        <dt>Current CARP demotion level</dt>
        <dd>{carp.demotion ?? "-"}</dd>
      </dl>
    </section>
  );
}

export function VipStatus() {
  const [tab, setTab] = useState("addresses");
  const [modes, setModes] = useState(["carp"]);
  const [carp, setCarp] = useState(null);
  const [version, setVersion] = useState(0);
  const statusCell = (column, row) => {
    const icon = row.status === "MASTER" ? <Play size={14} className="yes" /> : row.status === "BACKUP" ? <Play size={14} className="faint" /> : row.status === "DISABLED" ? <X size={14} className="ifc-plug down" /> : <Info size={14} />;
    return <span>{icon} {row.status_txt}</span>;
  };
  return (
    <>
      <nav className="tabs" aria-label="Page sections">
        {[["addresses", "Addresses"], ["pfsync", "pfSync nodes"]].map(([id, label]) => (
          <a key={id} href={`#${id}`} aria-current={tab === id ? "page" : undefined} onClick={(event) => { event.preventDefault(); setTab(id); }}>{label}</a>
        ))}
      </nav>
      <div style={{ display: tab === "addresses" ? "contents" : "none" }}>
          <MvcGrid
            key={`${modes.join()}-${version}`}
            spec={{
              search: "/api/diagnostics/interface/get_vip_status",
              title: "Addresses",
              readOnly: true,
              rowKey: (row, index) => `${row.subnet}-${index}`,
              requestExtra: () => (modes.length ? { mode: modes } : {}),
              onData: (data) => setCarp(data?.carp ?? null),
              toolbar: (
                <label className="ifc-filter">
                  Filter type
                  <select multiple size={1} aria-label="Filter type" value={modes} onChange={(event) => setModes([...event.target.selectedOptions].map((option) => option.value))}>
                    <option value="ipalias">IP Alias</option>
                    <option value="carp">CARP</option>
                  </select>
                </label>
              ),
              columns: [col("interface", "Interface"), col("vhid", "VHID", { formatter: "vhid" }), col("subnet", "Address"), col("status", "Status", { formatter: "status" })],
              formatters: { vhid: (column, row) => row.vhid_txt, status: statusCell },
            }}
          />
          <CarpStatus carp={carp} reload={() => setVersion((value) => value + 1)} />
      </div>
      <div style={{ display: tab === "pfsync" ? "contents" : "none" }}>
        <MvcGrid
          spec={{
            search: "/api/diagnostics/interface/get_pfsync_nodes",
            title: "pfSync nodes",
            readOnly: true,
            rowKey: (row, index) => `${row.creatorid}-${index}`,
            columns: [col("creatorid", "Hostid"), col("this", "This node", { type: "boolean", formatter: "boolean" })],
          }}
        />
      </div>
    </>
  );
}

