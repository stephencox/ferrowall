// System: High Availability: Status (hasync_status.volt): the backup
// firewall's versions and its services, with sync-and-restart actions.
import { useState } from "react";
import { LoaderCircle, Play, RotateCw, Square } from "lucide-react";
import { postJson } from "../../lib/api.js";
import { ServerGrid, useApi } from "./common.jsx";

export function HaStatus() {
  const version = useApi("/api/core/hasync_status/version");
  const [busy, setBusy] = useState(null);
  const [version2, setVersion2] = useState(0);
  if (version.loading && !version.data) return <div className="notice"><p>Loading....</p></div>;
  const response = version.data?.response;
  if (!response?.firmware) {
    return <div className="notice bad"><p>The backup firewall is not accessible (check user credentials).</p></div>;
  }
  async function act(action, row) {
    setBusy(`${action}:${row.uid}`);
    await postJson(`/api/core/hasync_status/${action}/${row.name ?? ""}/${row.id ?? ""}`, {});
    setBusy(null);
    setVersion2((value) => value + 1);
  }
  async function restartAll() {
    setBusy("all");
    await postJson("/api/core/hasync_status/restart_all", {});
    setBusy(null);
    setVersion2((value) => value + 1);
  }
  const icon = (key, Icon) => (busy === key ? <LoaderCircle size={14} className="spin" /> : <Icon size={14} />);
  const columns = [
    { id: "uid", label: "ID", hidden: true },
    { id: "name", label: "Service" },
    { id: "description", label: "Description" },
    {
      id: "status",
      label: "Status",
      width: "9em",
      sortable: false,
      render: (row) => (
        <span className="system-inline">
          {row.status ? <span className="system-badge ok"><Play size={11} /></span> : <span className="system-badge bad"><Square size={11} /></span>}
          {row.status ? (
            <>
              <button type="button" className="icon" title="Synchronize and Restart" disabled={Boolean(busy)} onClick={() => act("restart", row)}>{icon(`restart:${row.uid}`, RotateCw)}</button>
              {!row.nocheck ? <button type="button" className="icon" title="Stop" disabled={Boolean(busy)} onClick={() => act("stop", row)}>{icon(`stop:${row.uid}`, Square)}</button> : null}
            </>
          ) : (
            <button type="button" className="icon" title="Start" disabled={Boolean(busy)} onClick={() => act("start", row)}>{icon(`start:${row.uid}`, Play)}</button>
          )}
        </span>
      ),
    },
  ];
  return (
    <>
      <section className="panel">
        <header className="panel-head"><h2>Backup firewall versions</h2></header>
        <div className="table-wrap">
          <table>
            <thead><tr><th>Firmware</th><th>Base</th><th>Kernel</th></tr></thead>
            <tbody>
              <tr>
                <td>{response.firmware?.version}</td>
                <td>{response.base?.version}</td>
                <td>{response.kernel?.version}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
      {response.firmware.version !== response.firmware._my_version ? (
        <div className="notice bad"><p>Remote version differs from this machines, please update first before using any of the actions below to avoid breakage.</p></div>
      ) : null}
      <ServerGrid
        search="/api/core/hasync_status/services"
        columns={columns}
        rowKey="uid"
        version={version2}
        tools={
          <span className="system-inline small">
            Synchronize and reconfigure all
            <button type="button" className="icon" title="Synchronize and restart all services" disabled={Boolean(busy)} onClick={restartAll}>{icon("all", RotateCw)}</button>
          </span>
        }
      />
    </>
  );
}
