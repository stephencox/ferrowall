// Interfaces: Wireless: <descr> Status (status_wireless.php?if=<if>): the nearby access
// points (`ifconfig <dev> list scan`), the associated stations (`list sta`) and Rescan.
import { useEffect, useState, useTransition } from "react";
import { LoaderCircle, PlusCircle } from "lucide-react";
import { Skeleton } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { go, useRouteParts } from "../../lib/router.js";

export function WirelessStatus({ ifname }) {
  const { query } = useRouteParts();
  const name = query.get("if") || ifname || "";
  const [data, setData] = useState(null);
  const [version, setVersion] = useState(0);
  const [pending, start] = useTransition();
  useEffect(() => {
    // "if no interface is provided this invoke is invalid": PHP redirects to /index.php.
    if (!name) {
      go("/index.php");
      return;
    }
    let live = true;
    setData(null);
    getJson(`/api/interfaces/wireless_status/get/${encodeURIComponent(name)}`).then((reply) => live && setData(reply)).catch(() => live && setData({ scan: [], sta: [] }));
    return () => {
      live = false;
    };
  }, [name, version]);
  // ?rescanwifi=1 (the Rescan link): scan, then show the page again without the parameter.
  useEffect(() => {
    if (name && query.get("rescanwifi")) {
      start(async () => {
        await postJson(`/api/interfaces/wireless_status/rescan/${encodeURIComponent(name)}`, {});
        go(`/status_wireless.php?if=${name}`);
        setVersion((v) => v + 1);
      });
    }
  }, [name, query]);
  const rescan = () =>
    start(async () => {
      await postJson(`/api/interfaces/wireless_status/rescan/${encodeURIComponent(name)}`, {});
      setVersion((v) => v + 1);
    });
  return (
    <>
      <section className="panel grid">
        <header className="panel-head">
          <h2>Nearby access points or ad-hoc peers</h2>
          <div className="grow" />
          <button type="button" className="btn primary small" disabled={pending || !name} onClick={rescan}>
            {pending ? <LoaderCircle size={14} className="spin" /> : <PlusCircle size={14} />} Rescan
          </button>
        </header>
        {data === null ? <Skeleton rows={3} /> : (
          <div className="table-wrap">
            <table>
              <thead><tr><th>SSID</th><th>BSSID</th><th>CHAN</th><th>RATE</th><th>RSSI</th><th>INT</th><th>CAPS</th></tr></thead>
              <tbody>
                {(data.scan ?? []).map((row, index) => (
                  <tr key={index}>
                    <td className="mono" style={{ whiteSpace: "pre" }}>{row.ssid}</td>
                    <td className="mono">{row.bssid}</td>
                    <td>{row.chan}</td>
                    <td>{row.rate}</td>
                    <td>{row.rssi}</td>
                    <td>{row.int}</td>
                    <td>{row.caps}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
      <section className="panel grid">
        <header className="panel-head"><h2>Associated or ad-hoc peers</h2></header>
        {data === null ? <Skeleton rows={3} /> : (
          <div className="table-wrap">
            <table>
              <thead><tr><th>ADDR</th><th>AID</th><th>CHAN</th><th>RATE</th><th>RSSI</th><th>IDLE</th><th>TXSEQ</th><th>RXSEQ</th><th>CAPS</th><th>ERP</th></tr></thead>
              <tbody>
                {(data.sta ?? []).map((row, index) => (
                  <tr key={index}>
                    <td className="mono">{row.addr}</td><td>{row.aid}</td><td>{row.chan}</td><td>{row.rate}</td><td>{row.rssi}</td>
                    <td>{row.idle}</td><td>{row.txseq}</td><td>{row.rxseq}</td><td>{row.caps}</td><td>{row.erp}</td>
                  </tr>
                ))}
              </tbody>
              <tfoot>
                <tr>
                  <td colSpan={10} className="small">
                    <b>Flags:</b> A = authorized, E = Extended Rate (802.11g), P = Power save mode<br />
                    <b>Capabilities:</b> E = ESS (infrastructure mode), I = IBSS (ad-hoc mode), P = privacy (WEP/TKIP/AES), S = Short preamble, s = Short slot time
                  </td>
                </tr>
              </tfoot>
            </table>
          </div>
        )}
      </section>
    </>
  );
}
