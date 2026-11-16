// Services: DHCRelay, Router Advertisements, Network Time status
// (views/OPNsense/DHCRelay/relay.volt, Radvd/settings.volt, Ntpd/status.volt).
import { useEffect, useState } from "react";
import { getJson } from "../../lib/api.js";
import { ApplyButton, MvcGrid, RecordGrid, ServiceBar, col, gridColumns } from "./kit.jsx";
import { LogView } from "./logs.jsx";

const LED = { green: "var(--ok)", red: "var(--bad)", grey: "var(--muted)" };

export function DhcRelay() {
  const [tick, setTick] = useState(0);
  const S = "/api/dhcrelay/settings";
  const relayColumns = gridColumns("DHCRelay/dialogRelay");
  const at = relayColumns.findIndex((column) => column.id === "enabled");
  relayColumns.splice(at + 1, 0, {
    id: "status",
    label: "Status",
    visible: true,
    sortable: false,
    render: (row) => <span title={row.status} style={{ color: LED[row.status] ?? LED.grey }}>●</span>,
  });
  return (
    <>
      <MvcGrid title="Destinations" api={{ search: `${S}/search_dest`, get: `${S}/get_dest`, set: `${S}/set_dest`, add: `${S}/add_dest`, del: `${S}/del_dest` }} record="destination" form="DHCRelay/dialogDest" noun="destination" dialogTitle="Edit DHCP destination" apply="/api/dhcrelay/service/reconfigure" />
      <MvcGrid
        title="Relays"
        api={{ search: `${S}/search_relay`, get: `${S}/get_relay`, set: `${S}/set_relay`, add: `${S}/add_relay`, del: `${S}/del_relay`, toggle: `${S}/toggle_relay` }}
        record="relay"
        form="DHCRelay/dialogRelay"
        columns={relayColumns}
        noun="relay"
        dialogTitle="Edit DHCP relay"
        apply="/api/dhcrelay/service/reconfigure"
        reloadKey={tick}
      />
      <div className="panel savebar">
        <span>Apply the saved relays.</span>
        <div className="grow" />
        <ApplyButton url="/api/dhcrelay/service/reconfigure" onDone={() => setTick((v) => v + 1)} />
      </div>
    </>
  );
}

export function Radvd() {
  const [tick, setTick] = useState(0);
  const S = "/api/radvd/settings";
  return (
    <>
      <ServiceBar module="radvd" refreshKey={tick} />
      <MvcGrid api={{ search: `${S}/search_entry`, get: `${S}/get_entry`, set: `${S}/set_entry`, add: `${S}/add_entry`, del: `${S}/del_entry`, toggle: `${S}/toggle_entry` }} record="entries" form="Radvd/dialogEntry" noun="entry" dialogTitle="Edit Entry" apply="/api/radvd/service/reconfigure" />
      <div className="panel savebar">
        <span>Apply the saved router advertisements.</span>
        <div className="grow" />
        <ApplyButton url="/api/radvd/service/reconfigure" onDone={() => setTick((v) => v + 1)} />
      </div>
    </>
  );
}

export function NtpStatus() {
  const [meta, setMeta] = useState(null);
  const [gps, setGps] = useState(null);
  useEffect(() => {
    getJson("/api/ntpd/service/meta").then(setMeta).catch(() => setMeta({}));
    getJson("/api/ntpd/service/gps").then((data) => setGps(data?.gps ?? {})).catch(() => setGps({}));
  }, []);
  const tip = (key, label) => <span title={meta?.key?.[key]}>{label}{meta?.key?.[key] ? " ⓘ" : ""}</span>;
  const columns = [
    col("status", tip("status", "Status"), {
      sortable: false,
      render: (row) => {
        const symbol = meta?.symbols?.status?.[row.status];
        return symbol ? <span title={symbol.descr}>{symbol.status} ⓘ</span> : row.status;
      },
    }),
    ...["server:Server", "refid:Ref ID", "stratum:Stratum"].map((item) => {
      const [key, label] = item.split(":");
      return col(key, tip(key, label), { sortable: false });
    }),
    col("type", tip("type", "Type"), {
      sortable: false,
      render: (row) => {
        const text = meta?.symbols?.connection_type?.[row.type];
        return text ? <span title={text}>{row.type} ⓘ</span> : row.type;
      },
    }),
    ...["when:When", "poll:Poll", "reach:Reach", "delay:Delay", "offset:Offset", "jitter:Jitter"].map((item) => {
      const [key, label] = item.split(":");
      return col(key, tip(key, label), { sortable: false });
    }),
  ];
  return (
    <>
      {meta ? <RecordGrid url="/api/ntpd/service/status" columns={columns} sortable={false} pageSizes={[-1]} /> : null}
      {gps?.ok ? (
        <section className="panel">
          <header className="panel-head">
            <h2>GPS Information</h2>
          </header>
          <div className="services-body">
            {gps.lat !== undefined && gps.lon !== undefined ? (
              <>
                <div>
                  <strong>Latitude:</strong> {Number(gps.lat).toFixed(5)} ({gps.lat_deg}° {(gps.lat_min * 60).toFixed(5)}
                  {gps.lat_dir})
                </div>
                <div>
                  <strong>Longitude:</strong> {Number(gps.lon).toFixed(5)} ({gps.lon_deg}° {(gps.lon_min * 60).toFixed(5)}
                  {gps.lon_dir})
                </div>
                <div>
                  <a target="_gmaps" rel="noreferrer" href={`https://maps.google.com/?q=${gps.lat},${gps.lon}`}>
                    View on Google Maps
                  </a>
                </div>
              </>
            ) : null}
            {gps.alt !== undefined ? (
              <div>
                <strong>Altitude:</strong> {gps.alt} {gps.alt_unit || ""}
              </div>
            ) : null}
            {gps.sat !== undefined || gps.gps_satview !== undefined ? (
              <div>
                <strong>Satellites:</strong> {gps.gps_satview ? `in view ${gps.gps_satview}` : ""}
                {gps.gps_satview && gps.sat ? ", " : ""}
                {gps.sat ? `in use ${gps.sat}` : ""}
              </div>
            ) : null}
          </div>
        </section>
      ) : null}
    </>
  );
}

export const logs = {
  dhcrelay: () => <LogView scope="dhcrelay" />,
  dnsmasq: () => <LogView scope="dnsmasq" />,
  kea: () => <LogView scope="kea" />,
  monit: () => <LogView scope="monit" />,
  ntpd: () => <LogView scope="ntpd" />,
};
