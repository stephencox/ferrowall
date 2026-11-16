// System: Configuration: Defaults (defaults.volt): the full factory reset
// and the reset of individual configuration sections.
import { useState } from "react";
import { LoaderCircle, RotateCcw } from "lucide-react";
import { Modal, useToast } from "../../components/ui.jsx";
import { postJson } from "../../lib/api.js";
import { useApi, useConfirm } from "./common.jsx";

function Full() {
  const defaults = useApi("/api/core/defaults/get");
  const [running, setRunning] = useState(false);
  const [ask, dialog] = useConfirm();
  async function reset() {
    if (!(await ask("Reset the firewall to factory defaults and power it off?", { title: "Configuration defaults", yes: "Yes" }))) return;
    setRunning(true);
    postJson("/api/core/defaults/factory_defaults", {});
  }
  const ip = defaults.data?.default_ip;
  if (!ip) return <p className="faint" style={{ padding: 16 }}>{defaults.loading ? "Loading…" : ""}</p>;
  return (
    <section className="panel" id="defaults_form">
      <div className="system-formbody">
        <p><strong>If you click &quot;Yes&quot;, the system will:</strong></p>
        <ul>
          <li>Reset to factory defaults</li>
          <li id="ip_placeholder">LAN IP address will be reset to {ip}</li>
          <li>System will be configured as a DHCP server on the default LAN interface</li>
          <li>WAN interface will be set to obtain an address automatically from a DHCP server</li>
          <li>Admin user name and password will be reset</li>
          <li>Shut down after changes are complete</li>
        </ul>
        <p><strong>Are you sure you want to proceed?</strong></p>
      </div>
      <div className="system-actions">
        <button type="button" id="system_defaults" className="btn danger" onClick={reset}>Yes</button>
        <a className="btn" href="/">No</a>
      </div>
      {running ? (
        <Modal title="Configuration defaults" onClose={() => {}}>
          <p><LoaderCircle size={15} className="spin" /> The system will install the configuration defaults now and power off when finished.</p>
        </Modal>
      ) : null}
      {dialog}
    </section>
  );
}

function Components() {
  const sections = useApi("/api/core/defaults/get_installed_sections");
  const [picked, setPicked] = useState([]);
  const [ask, dialog] = useConfirm();
  const toast = useToast();
  const items = sections.data?.items ?? [];
  async function reset() {
    const confirmed = await ask(
      <p style={{ whiteSpace: "pre-line" }}>{"Are you sure you want to reset selected configuration sections?\n Removing parts of the configuration does not warrant consistency and may lead to unexpected behavior."}</p>,
      { title: "Reset" },
    );
    if (!confirmed) return;
    const result = await postJson("/api/core/defaults/reset", { items: picked });
    if (result?.status !== "ok") toast(result?.errorMessage || "Reset failed.", "bad");
    setPicked([]);
    sections.reload();
  }
  return (
    <section className="panel">
      <header className="panel-head"><h2>Danger zone, only reset configuration sections if you understand the impact.</h2></header>
      <div className="system-row">
        <label htmlFor="sections">Sections</label>
        <div className="system-inline" style={{ alignItems: "flex-start" }}>
          <select id="sections" multiple size={10} value={picked} onChange={(event) => setPicked([...event.target.selectedOptions].map((option) => option.value))} style={{ flex: 1, maxWidth: 620 }}>
            {items.map((item) => (
              <option key={item.id} value={item.id}>{`${item.description} [${item.id}]${item.installed === "0" ? " (not installed)" : ""}`}</option>
            ))}
          </select>
          <button type="button" id="reset_sections" className="btn primary" disabled={!picked.length} onClick={reset}><RotateCcw size={15} /> Reset</button>
        </div>
      </div>
      {dialog}
    </section>
  );
}

export function Defaults() {
  const [tab, setTab] = useState("full");
  return (
    <>
      <div className="system-tabs" role="tablist">
        {[["full", "Full"], ["components", "Components"]].map(([key, label]) => (
          <button key={key} type="button" role="tab" aria-selected={tab === key} onClick={() => setTab(key)}>{label}</button>
        ))}
      </div>
      {/* both tab panes load on page load, as the volt's do */}
      <div hidden={tab !== "full"}><Full /></div>
      <div hidden={tab !== "components"}><Components /></div>
    </>
  );
}
