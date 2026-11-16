import { useActionState } from "react";
import { LoaderCircle, LogIn } from "lucide-react";
import { postJson, session } from "../lib/api.js";

export function Login() {
  const [state, action, pending] = useActionState(
    async (_previous, form) => {
      const username = String(form.get("username") || "");
      const password = String(form.get("password") || "");
      try {
        const data = await postJson("/api/core/auth/login", { username, password });
        if (data?.status !== "ok" || !data.token) {
          return { error: data?.status_msg === "authentication failed" || !data?.status_msg ? "Wrong username or password." : data.status_msg, username };
        }
        session.set(data.token, data.username);
        return { error: "", username };
      } catch (err) {
        return { error: `The firewall did not answer: ${err.message}`, username };
      }
    },
    { error: "", username: "root" },
  );

  return (
    <main className="login">
      <form className="login-card" action={action}>
        <div className="brand big">
          <span className="mark" aria-hidden="true">
            <svg viewBox="0 0 24 24" width="30" height="30">
              <path d="M3 5h18v3H6v8h15v3H3z" />
              <path d="M9 10.5h12v3H9z" opacity=".7" />
            </svg>
          </span>
          <span className="word">
            OPN<b>sense</b>
          </span>
        </div>
        <label>
          Username
          <input name="username" autoComplete="username" defaultValue={state.username} required autoFocus />
        </label>
        <label>
          Password
          <input name="password" type="password" autoComplete="current-password" required />
        </label>
        {state.error ? <p className="field-error" role="alert">{state.error}</p> : null}
        <button type="submit" className="btn primary wide" disabled={pending}>
          {pending ? <LoaderCircle size={16} className="spin" /> : <LogIn size={16} />} Sign in
        </button>
        <p className="faint small">Rust control plane for OPNsense. Accounts are the users in config.xml.</p>
      </form>
    </main>
  );
}
