// System: Settings: Tunables (tunables.volt), Logging (Syslog/index.volt)
// and Snapshots (snapshot.volt).
import { useEffect, useState } from "react";
import { CopyPlus, LoaderCircle, Pencil, Plus, RotateCcw, Trash2, Zap } from "lucide-react";
import { Modal, useToast } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { ServerGrid, useApi, useConfirm } from "./common.jsx";
import { ModelForm, ModelGrid } from "./ModelUI.jsx";

export function Tunables() {
  const [ask, dialog] = useConfirm();
  const [version, setVersion] = useState(0);
  const toast = useToast();
  async function reset() {
    if (!(await ask("Are you sure you want to reset all tunables back to factory defaults?", { title: "Tunables" }))) return;
    const response = await postJson("/api/core/tunables/reset", {});
    if (response?.status !== "ok") toast(response?.status === "no_default" ? "No factory defaults found." : "Reset failed.", "bad");
    setVersion((value) => value + 1);
  }
  return (
    <>
      <ModelGrid
        search="/api/core/tunables/search_item"
        get="/api/core/tunables/get_item"
        set="/api/core/tunables/set_item"
        add="/api/core/tunables/add_item"
        del="/api/core/tunables/del_item"
        recordKey="sysctl"
        bulk={{ del: true }}
        form="Core/tunable"
        noun="tunable"
        apply="/api/core/tunables/reconfigure"
        version={version}
        canDelete={(row) => /-/.test(row.uuid)}
        formatters={{
          tunable_type: (row) => ({ w: "runtime", t: "boot-time", r: "read-only", e: "environment" })[row.type] ?? row.type ?? "",
          tunable_value: (row) => (row.value === "" ? <span className="faint">{row.default_value ? `${row.default_value} (default)` : "default"}</span> : row.value),
        }}
        footerExtra={<button type="button" className="btn" onClick={reset} title="Reset to factory defaults"><RotateCcw size={15} /> Default</button>}
      />
      {dialog}
    </>
  );
}

function ServiceBadge({ url }) {
  // updateServiceControlUI() posts to the status action.
  const { data } = useApi(url, { method: "POST", interval: 15000 });
  const status = data?.status;
  if (!status) return null;
  return <span className={`system-badge ${status === "running" ? "ok" : status === "stopped" ? "bad" : ""}`}>{status}</span>;
}

export function Logging() {
  const [tab, setTab] = useState("local");
  const [ask, dialog] = useConfirm();
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  async function resetLogs() {
    if (!(await ask("Do you really want to reset the log files? This will erase all local log data.", { title: "Syslog" }))) return;
    setBusy(true);
    const response = await postJson("/api/syslog/service/reset", {});
    setBusy(false);
    if (response?.status !== "ok") toast("Error resetting Syslog", "bad");
    else toast("Log files reset.");
  }
  return (
    <>
      <div className="system-tabs" role="tablist">
        {[["local", "Local"], ["remote", "Remote"], ["statistics", "Statistics"]].map(([key, label]) => (
          <button key={key} type="button" role="tab" aria-selected={tab === key} onClick={() => setTab(key)}>{label}</button>
        ))}
        <div className="grow" />
        <ServiceBadge url="/api/syslog/service/status" />
      </div>
      {/* logging.volt builds all three tabs on load: settings, destinations and stats. */}
      <div hidden={tab !== "local"}>
        <ModelForm
          get="/api/syslog/settings/get"
          set="/api/syslog/settings/set"
          root="syslog"
          form="Syslog/local"
          apply="/api/syslog/service/reconfigure"
          footer={
            <button type="button" className="btn danger" disabled={busy} onClick={resetLogs}>
              {busy ? <LoaderCircle size={15} className="spin" /> : <Trash2 size={15} />} Reset Log Files
            </button>
          }
        />
      </div>
      <div hidden={tab !== "remote"}>
        <ModelGrid
          search="/api/syslog/settings/search_destinations"
          get="/api/syslog/settings/get_destination"
          set="/api/syslog/settings/set_destination"
          add="/api/syslog/settings/add_destination"
          del="/api/syslog/settings/del_destination"
          toggle="/api/syslog/settings/toggle_destination"
          recordKey="destination"
          form="Syslog/dialogDestination"
          noun="destination"
          apply="/api/syslog/service/reconfigure"
        />
      </div>
      <div hidden={tab !== "statistics"}>
        <ServerGrid
          search="/api/syslog/service/stats"
          rowKey="#"
          columns={[
            { id: "SourceName", label: "SourceName" },
            { id: "SourceId", label: "SourceId" },
            { id: "SourceInstance", label: "SourceInstance" },
            { id: "State", label: "State" },
            { id: "Type", label: "Type" },
            { id: "Number", label: "Number" },
            { id: "Description", label: "Description" },
          ]}
        />
      </div>
      {dialog}
    </>
  );
}

const snapshotStates = {
  N: "Snapshot is active right now",
  R: "Snapshot will be active after reboot",
  NR: "Snapshot is active and will be used on reboots",
  "-": "Snapshot is not active",
};

export function Snapshots() {
  const supported = useApi("/api/core/snapshots/is_supported");
  const [version, setVersion] = useState(0);
  const [editing, setEditing] = useState(null);
  const [ask, dialog] = useConfirm();
  const toast = useToast();
  if (!supported.data) return <section className="panel"><p className="faint" style={{ padding: 16 }}>Loading…</p></section>;
  if (!supported.data.supported) {
    return (
      <div className="notice">
        <p>Snapshots are only available when a ZFS file system is used.</p>
        <p>For more information on how to migrate to ZFS, please refer to our documentation or support resources.</p>
      </div>
    );
  }
  const reload = () => setVersion((value) => value + 1);
  async function activate(row) {
    const response = await postJson(`/api/core/snapshots/activate/${row.uuid}`, {});
    if (response?.errorMessage) toast(response.errorMessage, "bad");
    reload();
  }
  async function remove(row) {
    if (!(await ask(`Remove snapshot ${row.name}?`, { title: "Remove" }))) return;
    const response = await postJson(`/api/core/snapshots/del/${row.uuid}`, {});
    if (response?.errorMessage) toast(response.errorMessage, "bad");
    reload();
  }
  const columns = [
    { id: "uuid", label: "UUID", hidden: true },
    { id: "name", label: "Name" },
    { id: "active", label: "Active", render: (row) => <span title={snapshotStates[row.active ?? "-"]}>{row.active ?? "-"}</span> },
    { id: "mountpoint", label: "Mountpoint" },
    { id: "size", label: "Size" },
    { id: "created", label: "Created", render: (row) => (row.created ? new Date(Number(row.created) * 1000).toLocaleString() : "") },
    {
      id: "commands", label: "Commands", sortable: false,
      render: (row) => (
        <span className="system-inline">
          <button type="button" className="icon" title="Activate" onClick={() => activate(row)}><Zap size={14} /></button>
          <button type="button" className="icon" title="Edit" onClick={() => setEditing({ uuid: row.uuid })}><Pencil size={14} /></button>
          <button type="button" className="icon" title="Clone" onClick={() => setEditing({ uuid: row.uuid, clone: true })}><CopyPlus size={14} /></button>
          {row.active === "-" ? <button type="button" className="icon danger" title="Delete" onClick={() => remove(row)}><Trash2 size={14} /></button> : null}
        </span>
      ),
    },
  ];
  return (
    <>
      <ServerGrid
        search="/api/core/snapshots/search"
        columns={columns}
        version={version}
        footer={<button type="button" className="btn primary" onClick={() => setEditing({ uuid: null })}><Plus size={15} /> Add</button>}
      />
      {editing ? <SnapshotDialog editing={editing} onClose={() => setEditing(null)} onSaved={() => { setEditing(null); reload(); }} /> : null}
      {dialog}
    </>
  );
}

function SnapshotDialog({ editing, onClose, onSaved }) {
  const [values, setValues] = useState(null);
  const [error, setError] = useState("");
  const toast = useToast();
  useEffect(() => {
    getJson(editing.uuid ? `/api/core/snapshots/get/${editing.uuid}` : "/api/core/snapshots/get").then((data) => {
      setValues({ name: editing.clone ? `${data?.name ?? ""}-clone` : data?.name ?? "", note: data?.note ?? "", uuid: data?.uuid ?? "" });
    });
  }, [editing]);
  if (values === null) {
    return <Modal title="Edit snapshot" onClose={onClose}><p className="faint">Loading…</p></Modal>;
  }
  async function save() {
    const url = editing.uuid && !editing.clone ? `/api/core/snapshots/set/${editing.uuid}` : "/api/core/snapshots/add";
    const payload = editing.clone ? { uuid: editing.uuid, name: values.name, note: values.note } : { name: values.name, note: values.note };
    const response = await postJson(url, payload);
    if (response?.status === "failed") {
      setError(response?.validations?.name ?? "Save failed.");
      return;
    }
    if (response?.errorMessage) toast(response.errorMessage, "bad");
    onSaved();
  }
  return (
    <Modal
      title="Edit snapshot"
      onClose={onClose}
      footer={<><div className="grow" /><button type="button" className="btn" onClick={onClose}>Cancel</button><button type="button" className="btn primary" onClick={save}>Save</button></>}
    >
      <div className="dialog-form">
        <div className="field">
          <div className="field-label"><label htmlFor="snapshot-name">Name</label></div>
          <div className="field-control">
            <input id="snapshot-name" value={values.name} onChange={(event) => setValues({ ...values, name: event.target.value })} />
            {error ? <p className="field-error">{error}</p> : null}
          </div>
        </div>
        <div className="field">
          <div className="field-label"><label htmlFor="snapshot-note">Note</label></div>
          <div className="field-control"><textarea id="snapshot-note" rows={4} value={values.note} onChange={(event) => setValues({ ...values, note: event.target.value })} /></div>
        </div>
      </div>
    </Modal>
  );
}
