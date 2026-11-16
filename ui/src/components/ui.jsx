import { Component, createContext, useCallback, useContext, useEffect, useRef, useState, useTransition } from "react";
import { CircleCheck, LoaderCircle, TriangleAlert, X } from "lucide-react";
import { failure, postJson, saved } from "../lib/api.js";

// ---- toasts ----
const ToastContext = createContext(() => {});
export const useToast = () => useContext(ToastContext);

export function Toasts({ children }) {
  const [items, setItems] = useState([]);
  const push = useCallback((message, tone = "ok") => {
    const id = Math.random().toString(36).slice(2);
    setItems((current) => [...current.slice(-3), { id, message, tone }]);
    setTimeout(() => setItems((current) => current.filter((item) => item.id !== id)), tone === "bad" ? 7000 : 3500);
  }, []);
  return (
    <ToastContext.Provider value={push}>
      {children}
      <div className="toasts" role="status" aria-live="polite">
        {items.map((item) => (
          <div key={item.id} className={`toast ${item.tone}`}>
            {item.tone === "bad" ? <TriangleAlert size={16} /> : <CircleCheck size={16} />}
            <span>{item.message}</span>
            <button type="button" className="icon" aria-label="Dismiss" onClick={() => setItems((c) => c.filter((x) => x.id !== item.id))}>
              <X size={14} />
            </button>
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}

// ---- switch ----
export function Switch({ checked, onChange, label, disabled, id }) {
  return (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className={checked ? "switch on" : "switch"}
      onClick={() => onChange(!checked)}
    >
      <span />
    </button>
  );
}

// ---- modal ----
export function Modal({ title, onClose, children, footer, wide }) {
  const ref = useRef(null);
  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
    return () => dialog?.open && dialog.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className={wide ? "modal wide" : "modal"}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onClick={(event) => event.target === ref.current && onClose()}
    >
      <div className="modal-body">
        <header>
          <h2>{title}</h2>
          <button type="button" className="icon" aria-label="Close" onClick={onClose}>
            <X size={18} />
          </button>
        </header>
        <div className="modal-content">{children}</div>
        {footer ? <footer>{footer}</footer> : null}
      </div>
    </dialog>
  );
}

// ---- loading + errors ----
export function Skeleton({ rows = 4 }) {
  return (
    <div className="skeleton" aria-busy="true" aria-label="Loading">
      {Array.from({ length: rows }, (_, index) => (
        <span key={index} style={{ width: `${60 + ((index * 17) % 35)}%` }} />
      ))}
    </div>
  );
}

export class Boundary extends Component {
  state = { error: null };
  static getDerivedStateFromError(error) {
    return { error };
  }
  render() {
    if (this.state.error) {
      return (
        <div className="notice bad">
          <TriangleAlert size={18} />
          <div>
            <strong>This panel could not load.</strong>
            <p>{String(this.state.error.message || this.state.error)}</p>
            <button type="button" className="btn" onClick={() => this.setState({ error: null })}>
              Try again
            </button>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}

export function SampleTag() {
  return (
    <span className="tag sample" title="opn-api answers this read from fixtures/status, not from this firewall.">
      Sample data
    </span>
  );
}

// ---- apply banner (OPNsense's "apply changes" bar) ----
export function ApplyBanner({ url, onDone, label = "Apply" }) {
  const toast = useToast();
  const [pending, start] = useTransition();
  function apply() {
    start(async () => {
      const data = await postJson(url);
      if (saved(data)) {
        toast(data.event ? `Applied: ${data.event}` : "Changes applied.");
        onDone?.();
      } else {
        toast(failure(data, "Apply failed."), "bad");
      }
    });
  }
  return (
    <div className="apply-banner" role="alert">
      <span>The configuration has been changed. Apply it for the changes to take effect.</span>
      <button type="button" className="btn primary" onClick={apply} disabled={pending}>
        {pending ? <LoaderCircle size={15} className="spin" /> : null}
        {label}
      </button>
    </div>
  );
}

export function ApplyNow({ url, label = "Apply" }) {
  const toast = useToast();
  const [pending, start] = useTransition();
  return (
    <button
      type="button"
      className="btn"
      disabled={pending}
      onClick={() =>
        start(async () => {
          const data = await postJson(url);
          if (saved(data)) toast(data.event ? `Applied: ${data.event}` : "Changes applied.");
          else toast(failure(data, "Apply failed."), "bad");
        })
      }
    >
      {pending ? <LoaderCircle size={15} className="spin" /> : null}
      {label}
    </button>
  );
}
