// System: Firmware: Reporter (crash_reporter.php): probe for a crash report,
// show its contents, and dismiss or submit it (with contact e-mail and a
// problem description), or force a report with "Report an issue".
import { useEffect, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { getJson, postJson } from "../../lib/api.js";

const agent = () => (typeof navigator !== "undefined" ? navigator.userAgent : "");

export function Reporter() {
  const [state, setState] = useState(null);
  const [busy, setBusy] = useState(false);
  const [email, setEmail] = useState("");
  const [desc, setDesc] = useState("");
  const [error, setError] = useState("");
  const show = (data) => {
    setState(data);
    setEmail(data?.email ?? "");
    setDesc(data?.desc ?? "");
  };
  useEffect(() => {
    getJson(`/api/core/crash_reporter/status?agent=${encodeURIComponent(agent())}`).then(show).catch((err) => setError(String(err.message || err)));
  }, []);
  async function submit(value) {
    setBusy(true);
    try {
      show(await postJson("/api/core/crash_reporter/submit", { Submit: value, Email: email, Desc: desc, agent: agent() }));
    } catch (err) {
      setError(String(err.message || err));
    }
    setBusy(false);
  }
  if (error) return <section className="panel"><p className="system-error" style={{ padding: 16 }}>{error}</p></section>;
  if (!state) return <section className="panel"><p style={{ padding: 16 }}><LoaderCircle size={15} className="spin" /> Loading…</p></section>;
  return (
    <section className="panel system-reporter">
      {state.has_crashed ? (
        <>
          <div className="system-actions system-reporter-actions">
            {state.is_prod ? (
              <button type="button" className="btn primary" disabled={busy} onClick={() => submit("yes")}>Submit this report</button>
            ) : null}
            <button type="button" className="btn" disabled={busy} onClick={() => submit("no")}>Dismiss this report</button>
          </div>
          <div className="system-formbody">
            <p><strong>{state.message}</strong></p>
            {state.is_prod ? (
              <>
                <p>Would you like to submit this crash report to the developers?</p>
                <hr />
                <p>You can help us further by adding your contact information and a problem description. Please note that providing your contact information greatly improves the chances of bugs being fixed.</p>
                <p><input type="text" name="Email" aria-label="E-mail" placeholder="your@email.com" value={email} onChange={(event) => setEmail(event.target.value)} style={{ width: "100%", maxWidth: 520 }} /></p>
                <p><textarea rows={5} name="Desc" aria-label="Description" placeholder="A short problem description or steps to reproduce." value={desc} onChange={(event) => setDesc(event.target.value)} style={{ width: "100%", maxWidth: 720 }} /></p>
                <hr />
                <p>Please double-check the following contents to ensure you are comfortable submitting the following information.</p>
              </>
            ) : null}
          </div>
          {state.reports.map((report) => (
            <div key={report.name} className="system-section">
              <h3>{report.name}:</h3>
              <pre className="system-pre">{report.content}</pre>
            </div>
          ))}
        </>
      ) : (
        <>
          <div className="system-actions system-reporter-actions">
            <button type="button" className="btn primary" disabled={busy} onClick={() => submit("new")}>Report an issue</button>
          </div>
          <div className="system-formbody"><p><strong>{state.message}</strong></p></div>
        </>
      )}
    </section>
  );
}
