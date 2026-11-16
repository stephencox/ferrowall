// Lobby: Password (legacy system_usermanager_passwordmg.php): the signed-in
// user's password and GUI language, and the OTP seed request when the user's
// group is allowed one. The PHP page posts itself; this page uses the
// /api/core/passwordmg calls that port that POST branch.
import { useEffect, useRef, useState } from "react";
import { CircleHelp, Info, LoaderCircle, Ticket, X } from "lucide-react";
import QRCode from "qrcode";
import { getJson, postJson } from "../../lib/api.js";
import { Modal, Switch } from "../../components/ui.jsx";

/** jquery.qrcode's default: a 256x256 canvas of the otpauth:// URL. */
function OtpQrCode({ text }) {
  const canvas = useRef(null);
  useEffect(() => {
    if (canvas.current) QRCode.toCanvas(canvas.current, text, { width: 256, margin: 0, errorCorrectionLevel: "H" }).catch(() => {});
  }, [text]);
  return <canvas ref={canvas} width={256} height={256} className="lobby-otp-qr" aria-label="OTP seed QR code" data-otp-url={text} />;
}

export function PasswordPage() {
  const [info, setInfo] = useState(null);
  const [form, setForm] = useState({ passwordfld0: "", passwordfld1: "", passwordfld2: "", language: "" });
  const [errors, setErrors] = useState([]);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [help, setHelp] = useState(false);
  const [askOtp, setAskOtp] = useState(false);
  const [otp, setOtp] = useState(null);

  useEffect(() => {
    getJson("/api/core/passwordmg/get").then((data) => {
      setInfo(data);
      setForm((current) => ({ ...current, language: data?.language ?? "" }));
    });
  }, []);

  async function save(event) {
    event.preventDefault();
    setBusy(true);
    setMessage("");
    const data = await postJson("/api/core/passwordmg/set", form);
    setBusy(false);
    if (data?.result === "saved") {
      setErrors([]);
      setMessage(data.savemsg);
      setForm((current) => ({ ...current, passwordfld0: "", passwordfld1: "", passwordfld2: "" }));
    } else {
      setErrors(data?.input_errors ?? [data?.status_msg === "privilege denied" ? "Your account can open this page but not change it." : "The settings were not saved."]);
    }
  }

  async function requestOtp() {
    setAskOtp(false);
    const data = await postJson("/api/core/passwordmg/request_otp_seed", {});
    setOtp(data?.status === "ok" ? data : { failed: true });
  }

  if (info === null) return <section className="panel"><p className="faint">…</p></section>;
  const set = (name) => (event) => setForm((current) => ({ ...current, [name]: event.target.value }));
  const row = (label, control, helpText) => (
    <div className="lobby-form-row">
      <span className="lobby-form-label">
        <Info size={14} className="faint" /> {label}
      </span>
      <div>
        {control}
        {help && helpText ? <p className="field-help">{helpText}</p> : null}
      </div>
    </div>
  );

  return (
    <>
      {errors.length ? (
        <div className="notice bad lobby-notice" role="alert">
          <div>
            <strong>The following input errors were detected:</strong>
            <ul>
              {errors.map((error) => (
                <li key={error}>{error}</li>
              ))}
            </ul>
          </div>
        </div>
      ) : null}
      {message ? (
        <div className="lobby-notice lobby-info" role="status">
          {message}
        </div>
      ) : null}
      <section className="panel">
        <header className="panel-head">
          <h2>User Settings</h2>
          <div className="grow" />
          <label className="inline-switch">
            <Switch checked={help} onChange={setHelp} label="full help" />
            <CircleHelp size={14} /> full help
          </label>
        </header>
        <form className="lobby-form" onSubmit={save} autoComplete="off">
          {row("Old password", <input name="passwordfld0" type="password" autoComplete="new-password" value={form.passwordfld0} onChange={set("passwordfld0")} />)}
          {row("New password", <input name="passwordfld1" type="password" autoComplete="new-password" value={form.passwordfld1} onChange={set("passwordfld1")} />)}
          {row("Confirmation", <input name="passwordfld2" type="password" autoComplete="new-password" value={form.passwordfld2} onChange={set("passwordfld2")} />)}
          {row(
            "Language",
            <select name="language" value={form.language ?? ""} onChange={set("language")}>
              <option value="">System defaults</option>
              {(info.languages ?? []).map(({ value, label }) => (
                <option key={value} value={value}>
                  {label}
                </option>
              ))}
            </select>,
            "Choose a language for the web GUI.",
          )}
          <div className="lobby-form-row">
            <span />
            <div>
              <button type="submit" className="btn primary" disabled={busy}>
                {busy ? <LoaderCircle size={15} className="spin" /> : null} Save
              </button>
            </div>
          </div>
        </form>
      </section>
      {info.allow_otp ? (
        <section className="panel">
          <header className="panel-head">
            <h2>OTP</h2>
          </header>
          <div className="lobby-form">
            {row(
              "Request new OTP seed",
              otp ? (
                otp.failed ? (
                  <X size={48} className="lobby-bad" aria-label="The OTP seed was not changed." />
                ) : (
                  <OtpQrCode text={otp.otp_seed_url} />
                )
              ) : (
                <button type="button" className="btn primary" onClick={() => setAskOtp(true)} aria-label="Request new OTP seed">
                  <Ticket size={15} />
                </button>
              ),
            )}
          </div>
        </section>
      ) : null}
      {askOtp ? (
        <Modal
          title="OTP"
          onClose={() => setAskOtp(false)}
          footer={
            <>
              <button type="button" className="btn" onClick={() => setAskOtp(false)}>
                No
              </button>
              <button type="button" className="btn primary" onClick={requestOtp}>
                Yes
              </button>
            </>
          }
        >
          <p>Are you sure you want to request a new OTP token? The previous token will not be valid after this action.</p>
        </Modal>
      ) : null}
    </>
  );
}
