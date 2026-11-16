// System: Configuration: History (backup_history.volt): pick two revisions,
// see their diff, and revert to, remove or download the first one.
import { useEffect, useState } from "react";
import { CloudDownload, RotateCcw, Trash2 } from "lucide-react";
import { useToast } from "../../components/ui.jsx";
import { postJson } from "../../lib/api.js";
import { useApi, useConfirm } from "./common.jsx";

const label = (item) => `${item.time_iso} ${item.username} ${item.description}`;

export function History() {
  const providers = useApi("/api/core/backup/providers");
  const [provider, setProvider] = useState("this");
  const backups = useApi(`/api/core/backup/backups/${provider}`);
  const items = backups.data?.items ?? [];
  const [first, setFirst] = useState("");
  const [second, setSecond] = useState("");
  const [ask, dialog] = useConfirm();
  const toast = useToast();
  useEffect(() => {
    setFirst(items[0]?.id ?? "");
    setSecond(items[1]?.id ?? items[0]?.id ?? "");
  }, [backups.data]);
  const diff = useApi(first && second ? `/api/core/backup/diff/${provider}/${first}/${second}` : null);
  const lines = diff.data?.items ?? [];
  const chosen = items.find((item) => item.id === first);
  const decode = (text) => text.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#039;/g, "'").replace(/&amp;/g, "&");

  async function revert() {
    if (!(await ask(<p>Restore from Configuration Backup<br />{chosen ? label(chosen) : ""}</p>, { title: "Confirmation required" }))) return;
    const response = await postJson(`/api/core/backup/revert_backup/${first}`, {});
    toast(response?.status === "reverted" ? "Configuration reverted." : "Revert failed.", response?.status === "reverted" ? "ok" : "bad");
    backups.reload();
  }
  async function remove() {
    if (!(await ask(<p>Remove Configuration Backup<br />{chosen ? label(chosen) : ""}</p>, { title: "Confirmation required" }))) return;
    const response = await postJson(`/api/core/backup/delete_backup/${first}`, {});
    if (response?.status !== "deleted") toast("The backup was not removed.", "bad");
    backups.reload();
  }
  return (
    <>
      <section className="panel">
        <div className="system-row">
          <label htmlFor="history-host">Host</label>
          <select id="history-host" value={provider} onChange={(event) => setProvider(event.target.value)}>
            {Object.entries(providers.data?.items ?? { this: { description: "This Firewall" } }).map(([key, item]) => (
              <option key={key} value={key}>{item.description}</option>
            ))}
          </select>
        </div>
        {items.length ? (
          <div className="system-row">
            <label>Backups (compare)</label>
            <div className="system-form">
              <select aria-label="First backup" value={first} onChange={(event) => setFirst(event.target.value)}>
                {items.map((item) => <option key={item.id} value={item.id}>{label(item)}</option>)}
              </select>
              <div className="system-inline" style={{ margin: "6px 0" }}>
                {provider === "this" ? (
                  <>
                    <button type="button" className="btn small" title="Revert to this configuration" onClick={revert}><RotateCcw size={13} /> Revert</button>
                    <button type="button" className="btn small danger" title="Remove this backup" onClick={remove}><Trash2 size={13} /> Remove</button>
                  </>
                ) : null}
                <a className="btn small" title="Download this backup" href={`/api/core/backup/download/${provider}/${first}`}><CloudDownload size={13} /> Download</a>
              </div>
              <select aria-label="Second backup" value={second} onChange={(event) => setSecond(event.target.value)}>
                {items.map((item) => <option key={item.id} value={item.id}>{label(item)}</option>)}
              </select>
            </div>
          </div>
        ) : (
          <p className="faint" style={{ padding: "8px 16px" }}>{backups.loading ? "Loading…" : "No backups available"}</p>
        )}
      </section>
      {items.length ? (
        <section className="panel">
          <header className="panel-head"><h2>Changes between selected versions</h2></header>
          <pre className="system-diff">
            {lines.map((line, index) => {
              const text = decode(String(line));
              const kind = text.startsWith("@@") ? "hunk" : text.startsWith("+") && !text.startsWith("+++") ? "add" : text.startsWith("-") && !text.startsWith("---") ? "del" : "";
              return <div key={index} className={kind}>{text}</div>;
            })}
          </pre>
        </section>
      ) : null}
      {dialog}
    </>
  );
}
