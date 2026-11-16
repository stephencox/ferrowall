// The stock header's system status (opnsense_status.js): a dot coloured by the
// worst pending notice, a dialog listing them with dismiss buttons, and a
// banner for banner-type notices. All from /api/core/system/status.
import { useCallback, useEffect, useState } from "react";
import { Circle, X } from "lucide-react";
import { Modal } from "./ui.jsx";
import { getJson, postJson } from "../lib/api.js";
import { go } from "../lib/router.js";

const tone = { ERROR: "bad", WARNING: "warn", NOTICE: "info" };

/** Status for the page at `route` (PHP passes window.location.pathname). */
export function useSystemStatus(route) {
  const [status, setStatus] = useState(null);
  const path = route.split(/[!?]/)[0] || "/";
  const refresh = useCallback(() => {
    getJson(`/api/core/system/status?path=${encodeURIComponent(path)}`)
      .then((data) => setStatus(data?.metadata ? { ...data, subsystems: data.subsystems && typeof data.subsystems === "object" ? data.subsystems : {} } : null))
      .catch(() => setStatus(null));
  }, [path]);
  useEffect(refresh, [refresh]);
  return { status, refresh };
}

const entries = (status) => Object.entries(status?.subsystems ?? {}).filter(([, subject]) => subject.status !== "OK");

export function StatusDot({ status, refresh }) {
  const [open, setOpen] = useState(false);
  if (!status) return null;
  const level = status.metadata.system.status;
  const items = entries(status).filter(([, subject]) => !subject.isBanner);
  const { dialogTitle, dialogCloseButton } = status.metadata.translations;
  async function dismiss(name) {
    await postJson("/api/core/system/dismiss_status", { subject: name }).catch(() => null);
    refresh();
  }
  return (
    <>
      <button
        type="button"
        className={`icon status-dot ${tone[level] ?? "quiet"}`}
        data-region="system-status"
        title="Show system status"
        aria-label={`System status: ${items.length ? `${items.length} pending` : "no pending messages"}`}
        onClick={() => setOpen(true)}
      >
        <Circle size={13} fill="currentColor" />
      </button>
      {open ? (
        <Modal
          title={dialogTitle}
          onClose={() => setOpen(false)}
          footer={<button type="button" className="btn" onClick={() => setOpen(false)}>{dialogCloseButton}</button>}
        >
          <ul className="status-list">
            {items.length ? (
              items.map(([name, subject]) => (
                <li key={name} className={tone[subject.status] ?? "quiet"}>
                  <button
                    type="button"
                    className="status-item"
                    disabled={!subject.location && subject.persistent}
                    onClick={() => {
                      if (!subject.location) return;
                      setOpen(false);
                      go(subject.location);
                    }}
                  >
                    <Circle size={11} fill="currentColor" className="status-mark" />
                    <span className="status-text">
                      <strong>{subject.title}</strong>
                      {subject.age ? <small> ({subject.age})</small> : null}
                      <span className="status-message">{subject.message}</span>
                    </span>
                  </button>
                  {subject.persistent ? null : (
                    <button type="button" className="icon" aria-label={`Dismiss ${subject.title}`} title="Dismiss" onClick={() => dismiss(name)}>
                      <X size={15} />
                    </button>
                  )}
                </li>
              ))
            ) : (
              <li className="quiet">
                <span className="status-item">
                  <Circle size={11} fill="currentColor" className="status-mark" />
                  <span className="status-text">
                    <strong>System</strong>
                    <span className="status-message">No pending messages.</span>
                  </span>
                </span>
              </li>
            )}
          </ul>
        </Modal>
      ) : null}
    </>
  );
}

export function StatusBanner({ status }) {
  const banner = entries(status).find(([, subject]) => subject.isBanner)?.[1];
  if (!banner) return null;
  return (
    <div className={`status-banner ${banner.status === "ERROR" ? "bad" : banner.status === "WARNING" ? "warn" : "info"}`} role="status">
      {banner.message}
    </div>
  );
}
