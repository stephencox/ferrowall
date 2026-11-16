// Power: Reboot and Power: Power Off (Core/reboot.volt, Core/halt.volt). The
// page is the confirmation: Yes posts /api/core/system/reboot (or halt) and
// shows PHP's progress dialog; No goes back to the dashboard.
import { useEffect, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { postJson } from "../../lib/api.js";
import { Modal } from "../../components/ui.jsx";

const TEXT = {
  reboot: {
    question: "Are you sure you want to reboot the system?",
    title: "Your device is rebooting",
    message: "The system is rebooting now, please wait...",
    url: "/api/core/system/reboot",
  },
  halt: {
    question: "Are you sure you want to power off the system?",
    title: "Your device is powering off",
    message: "The system is powering off now.",
    url: "/api/core/system/halt",
  },
};

/** rebootWait(): after 45 s, try "/" every 2.5 s and go home once it answers. */
function useComeBack(active) {
  useEffect(() => {
    if (!active) return undefined;
    let timer = null;
    const probe = async () => {
      try {
        const controller = new AbortController();
        const abort = setTimeout(() => controller.abort(), 2500);
        const response = await fetch("/", { signal: controller.signal, cache: "no-store" });
        clearTimeout(abort);
        if (response.ok) {
          window.location.hash = "#/ui/core/dashboard";
          window.location.reload();
          return;
        }
      } catch {
        // still down
      }
      timer = setTimeout(probe, 2500);
    };
    timer = setTimeout(probe, 45000);
    return () => clearTimeout(timer);
  }, [active]);
}

export function ConfirmPower({ action = "reboot" }) {
  const text = TEXT[action] ?? TEXT.reboot;
  const [running, setRunning] = useState(false);
  useComeBack(running && action === "reboot");
  function confirm() {
    setRunning(true);
    postJson(text.url, {}).catch(() => {});
  }
  return (
    <section className="panel lobby-power">
      <p>
        <strong>{text.question}</strong>
      </p>
      <div className="lobby-power-actions">
        <button type="button" className="btn primary" onClick={confirm} disabled={running}>
          Yes
        </button>
        <a className="btn" href="#/ui/core/dashboard">
          No
        </a>
      </div>
      {running ? (
        <Modal title={text.title} onClose={() => {}}>
          <p className="lobby-inline">
            {text.message} {action === "reboot" ? <LoaderCircle size={16} className="spin" /> : null}
          </p>
        </Modal>
      ) : null}
    </section>
  );
}
