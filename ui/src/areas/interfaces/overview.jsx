// Interfaces: Overview (26.7 overview.volt): live interface grid with
// reload / settings / firewall rules / details commands and a JSON export.
import { useEffect, useState } from "react";
import { CloudDownload, Cog, Flame, Plug, RefreshCw, Search } from "lucide-react";
import { Modal, Skeleton } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { MvcGrid } from "./MvcGrid.jsx";

const col = (id, label, extra = {}) => ({ id, label, visible: true, type: "string", ...extra });

function Ips({ list }) {
  return (
    <div style={{ whiteSpace: "normal", lineHeight: 1.2 }}>
      {(list ?? []).map((ip, index) => (
        <div key={index} className="mono">
          {ip.ipaddr}{" "}
          {"vhid" in ip ? (
            <span className="ifc-badge" title={[`${ip.status} (freq. ${ip.advbase}/${ip.advskew})`, ip.peer, ip.peer6].filter(Boolean).join("\n")} style={{ background: ip.status === "MASTER" ? "green" : undefined, color: ip.status === "MASTER" ? "#fff" : undefined }}>
              vhid {ip.vhid}
            </span>
          ) : null}
        </div>
      ))}
    </div>
  );
}

function formatLinerate(value) {
  const number = Number(value);
  if (!Number.isNaN(number) && number > 0) {
    const units = ["", "K", "M", "G", "T", "P", "E", "Z", "Y"];
    const index = Math.floor(Math.log(number) / Math.log(1000));
    return index > 0 ? `${(number / 1000 ** index).toFixed(2)} ${units[index]}bit/s` : number.toFixed(2);
  }
  return "";
}

function DetailValue({ name, value }) {
  if (name === "line rate") return formatLinerate(String(value).split(" ")[0]);
  if (name === "ipv4" || name === "ipv6") return <Ips list={value} />;
  if (typeof value === "string" || Array.isArray(value)) {
    return String(value).split(",").map((part, index) => <div key={index}>{part}</div>);
  }
  if (value !== null && typeof value === "object") {
    const keys = Object.keys(value);
    return (
      <table>
        <thead><tr>{keys.map((key) => <th key={key}>{key}</th>)}</tr></thead>
        <tbody><tr>{keys.map((key) => <td key={key}>{Array.isArray(value[key]) ? value[key].join(", ") : String(value[key])}</td>)}</tr></tbody>
      </table>
    );
  }
  return String(value ?? "");
}

function Details({ device, onClose }) {
  const [data, setData] = useState(null);
  useEffect(() => {
    getJson(`/api/interfaces/overview/get_interface/${device}`).then((result) => setData(result?.message ?? {})).catch(() => setData({}));
  }, [device]);
  const entries = data ? Object.entries(data).filter(([, item]) => {
    const value = item?.value;
    if (value && typeof value === "object" && !Array.isArray(value)) {
      return !Object.values(value).some((inner) => inner && typeof inner === "object" && !Array.isArray(inner));
    }
    return true;
  }) : [];
  return (
    <Modal title={data?.description?.value ?? device} wide onClose={onClose} footer={<><div className="grow" /><button type="button" className="btn" onClick={onClose}>Close</button></>}>
      {!data ? <Skeleton rows={8} /> : (
        <div className="table-wrap">
          <table>
            <tbody>
              {entries.map(([key, item]) => (
                <tr key={key}>
                  <td>{item?.translation ?? key}</td>
                  <td><DetailValue name={key} value={item?.value} /></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Modal>
  );
}

export function Overview() {
  const [details, setDetails] = useState(null);
  const [busy, setBusy] = useState(null);
  const spec = {
    search: "/api/interfaces/overview/interfaces_info",
    title: "Overview",
    readOnly: true,
    rowKey: (row) => row.device,
    toolbar: (
      <a className="btn" href="/api/interfaces/overview/export" title="Download overview (json)" aria-label="Download overview (json)">
        <CloudDownload size={15} />
      </a>
    ),
    columns: [
      col("status", "Status", { formatter: "status", width: "5em" }),
      col("description", "Interface", { formatter: "interface" }),
      col("device", "Device", { width: "5em" }),
      col("vlan_tag", "VLAN", { formatter: "vlan", width: "3em" }),
      col("link_type", "Link Type"),
      col("ipv4", "IPv4", { formatter: "ipv4" }),
      col("ipv6", "IPv6", { formatter: "ipv6" }),
      col("gateways", "Gateway", { formatter: "gateways" }),
      col("routes", "Routes", { formatter: "routes" }),
    ],
    formatters: {
      status: (column, row) => (
        <span title={`${row.status}${row.enabled ? "" : " (disabled)"}`}>
          <Plug size={15} className={row.status === "up" ? "ifc-plug up" : "ifc-plug down"} aria-label={`${row.status}${row.enabled ? "" : " (disabled)"}`} />
        </span>
      ),
      interface: (column, row) => (row.identifier ? `${row.description} (${row.identifier})` : row.description),
      vlan: (column, row) =>
        row.vlan_tag ? (
          <span title={`${row.vlan?.proto === "802.1q" ? "QinQ" : "VLAN"} ${row.vlan_tag} / Parent: ${row.vlan?.parent || "none"}`}>{row.vlan_tag}</span>
        ) : "",
      ipv4: (column, row) => (row.ipv4 ? <Ips list={row.ipv4} /> : ""),
      ipv6: (column, row) => (row.ipv6 ? <Ips list={row.ipv6} /> : ""),
      gateways: (column, row) => (row.gateways ?? []).map((gateway, index) => <div key={index} className="mono">{gateway}</div>),
      routes: (column, row) => (row.routes ?? []).map((route, index) => <div key={index} className="mono">{route}</div>),
    },
    rowCommands: (row, reload) => (
      <span className="ifc-cmds">
        {["dhcp", "pppoe", "pptp", "l2tp", "ppp"].includes(row.link_type) ? (
          <button
            type="button"
            className="icon"
            title="Reload"
            aria-label="Reload"
            disabled={busy === row.identifier}
            onClick={async () => {
              setBusy(row.identifier);
              await postJson(`/api/interfaces/overview/reload_interface/${row.identifier}`);
              setTimeout(() => { setBusy(null); reload(); }, 1000);
            }}
          >
            <RefreshCw size={15} className={busy === row.identifier ? "spin" : ""} />
          </button>
        ) : null}
        {row.identifier && row.config && !row.config.internal_dynamic ? (
          <a className="icon" title="Settings" aria-label="Settings" href={`#/interfaces.php?if=${row.identifier}`}><Cog size={15} /></a>
        ) : null}
        {row.identifier && row.enabled ? (
          <a className="icon" title="Firewall Rules" aria-label="Firewall Rules" href={`#/ui/firewall/filter!interface=${row.identifier}`}><Flame size={15} /></a>
        ) : null}
        <button type="button" className="icon" title="Details" aria-label="Details" onClick={() => setDetails(row.device)}><Search size={15} /></button>
      </span>
    ),
  };
  return (
    <>
      <MvcGrid spec={spec} />
      {details ? <Details device={details} onClose={() => setDetails(null)} /> : null}
    </>
  );
}
