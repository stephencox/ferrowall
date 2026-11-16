// Services: Network Time legacy pages (services_ntpd.php, services_ntpd_gps.php, services_ntpd_pps.php).
// The API carries the page's $pconfig / form post as JSON (areas/services/legacy.rs).
import { useCallback, useEffect, useState, useTransition } from "react";
import { LoaderCircle, Minus, Play, Plus, RotateCw, Save, Square } from "lucide-react";
import { getJson, postJson } from "../../lib/api.js";
import { Skeleton, useToast } from "../../components/ui.jsx";
import { MultiSelect, message } from "./kit.jsx";

/** head.inc service widget for legacy pages: Core service list + start/stop/restart. */
export function LegacyServiceBar({ name }) {
  const [row, setRow] = useState(null);
  const [busy, start] = useTransition();
  const refresh = useCallback(async () => {
    const data = await postJson("/api/core/service/search", { searchPhrase: name, rowCount: -1 }).catch(() => null);
    setRow((data?.rows ?? []).find((item) => item.name === name || item.id === name) ?? null);
  }, [name]);
  useEffect(() => {
    refresh();
  }, [refresh]);
  if (!row) return null;
  const running = Number(row.running) === 1;
  const run = (verb) =>
    start(async () => {
      await postJson(`/api/core/service/${verb}/${name}`);
      await refresh();
    });
  return (
    <div className="services-bar" aria-label="Service control">
      <span className={`services-pill ${running ? "running" : "stopped"}`}>{running ? <Play size={12} /> : <Square size={12} />} {running ? "Running" : "Stopped"}</span>
      {busy ? <LoaderCircle size={15} className="spin" /> : null}
      {running ? (
        <>
          <button type="button" className="icon" title="Restart" aria-label="Restart service" onClick={() => run("restart")}><RotateCw size={15} /></button>
          <button type="button" className="icon" title="Stop" aria-label="Stop service" onClick={() => run("stop")}><Square size={15} /></button>
        </>
      ) : (
        <button type="button" className="icon" title="Start" aria-label="Start service" onClick={() => run("start")}><Play size={15} /></button>
      )}
    </div>
  );
}

function Row({ label, help, children }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="field">
      <div className="field-label">
        <label>{label}</label>
        {help ? (
          <button type="button" className={open ? "icon help on" : "icon help"} aria-label={`Help for ${label}`} onClick={() => setOpen(!open)}>
            i
          </button>
        ) : null}
      </div>
      <div className="field-control">
        {children}
        {open && help ? <p className="field-help">{help}</p> : null}
      </div>
    </div>
  );
}

const on = (value) => value !== "" && value !== null && value !== undefined && value !== false && value !== "0";

function Check({ checked, onChange, children }) {
  return (
    <label className="inline-switch" style={{ display: "flex", gap: 6 }}>
      <input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />
      {children}
    </label>
  );
}

function Errors({ list }) {
  return list?.length ? (
    <div className="notice bad">
      {list.map((text) => (
        <div key={text}>{text}</div>
      ))}
    </div>
  ) : null;
}

function useLegacy(url, root) {
  const toast = useToast();
  const [data, setData] = useState(null);
  const [errors, setErrors] = useState([]);
  const [saving, start] = useTransition();
  const load = useCallback(() => getJson(url).then(setData).catch(() => setData({})), [url]);
  useEffect(() => {
    load();
  }, [load]);
  const save = (post) =>
    start(async () => {
      const response = await postJson(url, { [root]: post });
      if (response?.result !== "saved") {
        setErrors(response?.input_errors ?? [message(response, "Save failed.")]);
        return;
      }
      setErrors([]);
      toast("The changes have been applied successfully.");
      load();
    });
  return { data, errors, saving, save };
}

function Advanced({ label, children }) {
  const [shown, setShown] = useState(false);
  return shown ? (
    children
  ) : (
    <span>
      <button type="button" className="btn small" onClick={() => setShown(true)}>Advanced</button> - {label}
    </span>
  );
}

export function NtpGeneral() {
  const { data, errors, saving, save } = useLegacy("/api/ntpd/settings/general", "ntpd");
  const [form, setForm] = useState(null);
  useEffect(() => {
    if (!data?.ntpd) return;
    const p = data.ntpd;
    const hosts = p.timeservers_host?.length ? p.timeservers_host : [""];
    setForm({
      servers: hosts.map((host) => ({
        host,
        prefer: p.timeservers_prefer?.includes(host),
        pool: p.timeservers_ispool?.includes(host),
        iburst: p.timeservers_iburst?.includes(host),
        noselect: p.timeservers_noselect?.includes(host),
      })),
      clientmode: on(p.clientmode),
      interface: p.interface ?? [],
      orphan: p.orphan ?? "",
      maxclock: p.maxclock ?? "",
      statsgraph: on(p.statsgraph),
      logpeer: on(p.logpeer),
      logsys: on(p.logsys),
      clockstats: on(p.clockstats),
      loopstats: on(p.loopstats),
      peerstats: on(p.peerstats),
      // inverted fields: the box is checked when the stored value is empty
      kod: !on(p.kod),
      limited: !on(p.limited),
      nomodify: !on(p.nomodify),
      noquery: Boolean(p.noquery),
      noserve: on(p.noserve),
      nopeer: !on(p.nopeer),
      notrap: !on(p.notrap),
      leapsec: p.leapsec ?? "",
      custom_options: p.custom_options ?? "",
    });
  }, [data]);
  if (!form) return <section className="panel"><Skeleton rows={8} /></section>;
  const set = (key, value) => setForm((current) => ({ ...current, [key]: value }));
  const setServer = (index, key, value) => setForm((current) => ({ ...current, servers: current.servers.map((server, at) => (at === index ? { ...server, [key]: value } : server)) }));
  function submit(event) {
    event.preventDefault();
    const box = (flag) => (flag ? "on" : "");
    const hosts = form.servers.map((server) => server.host.trim()).filter(Boolean);
    const pick = (key) => form.servers.filter((server) => server.host.trim() && server[key]).map((server) => server.host.trim());
    save({
      timeservers_host: hosts,
      timeservers_prefer: pick("prefer"),
      timeservers_ispool: pick("pool"),
      timeservers_iburst: pick("iburst"),
      timeservers_noselect: pick("noselect"),
      clientmode: box(form.clientmode),
      interface: form.interface,
      orphan: form.orphan,
      maxclock: form.maxclock,
      statsgraph: box(form.statsgraph),
      logpeer: box(form.logpeer),
      logsys: box(form.logsys),
      clockstats: box(form.clockstats),
      loopstats: box(form.loopstats),
      peerstats: box(form.peerstats),
      kod: box(form.kod),
      limited: box(form.limited),
      nomodify: box(form.nomodify),
      noquery: box(form.noquery),
      noserve: box(form.noserve),
      nopeer: box(form.nopeer),
      notrap: box(form.notrap),
      leapsec: form.leapsec,
      custom_options: form.custom_options,
    });
  }
  return (
    <>
      <LegacyServiceBar name="ntpd" />
      <Errors list={errors} />
      <form className="panel settings" onSubmit={submit}>
        <header className="panel-head">
          <h2>NTP Server Configuration</h2>
        </header>
        <fieldset>
          <Row label="Time servers" help="For best results three to five servers should be configured here. The Prefer option indicates that NTP should favor the use of this server more than all others. The Pool option indicates this entry is a pool of servers. The Do not use option indicates that NTP should not use this server for time, but stats for this server will be collected and displayed.">
            <table className="services-kv">
              <thead>
                <tr>
                  <th />
                  <th>Network</th>
                  <th>Prefer</th>
                  <th>Pool</th>
                  <th>Iburst</th>
                  <th>Do not use</th>
                </tr>
              </thead>
              <tbody>
                {form.servers.map((server, index) => (
                  <tr key={index}>
                    <td>
                      <button type="button" className="icon" aria-label="Remove time server" onClick={() => set("servers", form.servers.length > 1 ? form.servers.filter((_, at) => at !== index) : [{ host: "" }])}>
                        <Minus size={14} />
                      </button>
                    </td>
                    <td>
                      <input aria-label="Time server" value={server.host} onChange={(event) => setServer(index, "host", event.target.value)} />
                    </td>
                    {["prefer", "pool", "iburst", "noselect"].map((key) => (
                      <td key={key}>
                        <input
                          type="checkbox"
                          aria-label={key}
                          checked={Boolean(server[key])}
                          disabled={key === "pool" && server.host.endsWith(".pool.ntp.org")}
                          onChange={(event) => setServer(index, key, event.target.checked)}
                        />
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
            <button type="button" className="icon" aria-label="Add time server" onClick={() => set("servers", [...form.servers, { host: "" }])}>
              <Plus size={14} />
            </button>
          </Row>
          <Row label="Client mode" help="In client mode the NTP server is used to synchronize the time once and exits immediately afterwards.">
            <Check checked={form.clientmode} onChange={(value) => set("clientmode", value)}>Quit NTP server immediately after time synchronisation</Check>
          </Row>
          <Row label="Interfaces" help="Interfaces to listen on and send outgoing queries.">
            <MultiSelect label="All (recommended)" options={Object.entries(data.interfaces ?? {})} value={form.interface} onChange={(value) => set("interface", value)} />
          </Row>
          <Row label="Orphan mode" help="(0-15) Orphan mode allows the system clock to be used when no other clocks are available. The number here specifies the stratum reported during orphan mode and should normally be set to a number high enough to insure that any other servers available to clients are preferred over this server.">
            <input aria-label="Orphan mode" value={form.orphan} placeholder="12" onChange={(event) => set("orphan", event.target.value)} />
          </Row>
          <Row label="Maxclock" help="(2-99) Specify the maximum number of servers retained by the server discovery schemes. The default is 10.">
            <input aria-label="Maxclock" value={form.maxclock} placeholder="10" onChange={(event) => set("maxclock", event.target.value)} />
          </Row>
          <Row label="NTP graphs">
            <Check checked={form.statsgraph} onChange={(value) => set("statsgraph", value)}>Enable RRD graphs of NTP statistics</Check>
          </Row>
          <Row label="Syslog logging" help="These options enable additional messages from NTP to be written to the System Log.">
            <Check checked={form.logpeer} onChange={(value) => set("logpeer", value)}>Enable logging of peer messages</Check>
            <Check checked={form.logsys} onChange={(value) => set("logsys", value)}>Enable logging of system messages</Check>
          </Row>
          <Row label="Statistics logging">
            <Advanced label="Show statistics logging options">
              <p className="small">These options will create persistent daily log files in /var/log/ntp.</p>
              <Check checked={form.clockstats} onChange={(value) => set("clockstats", value)}>Enable logging of reference clock statistics</Check>
              <Check checked={form.loopstats} onChange={(value) => set("loopstats", value)}>Enable logging of clock discipline statistics</Check>
              <Check checked={form.peerstats} onChange={(value) => set("peerstats", value)}>Enable logging of NTP peer statistics</Check>
            </Advanced>
          </Row>
          <Row label="Access restrictions">
            <Advanced label="Show access restriction options">
              <p className="small">These options control access to NTP.</p>
              <Check checked={form.kod} onChange={(value) => set("kod", value)}>Enable Kiss-o&apos;-death packets</Check>
              <Check checked={form.limited} onChange={(value) => set("limited", value)}>Enable Rate limiting</Check>
              <Check checked={form.nomodify} onChange={(value) => set("nomodify", value)}>Deny state modifications (i.e. run time configuration) by ntpq and ntpdc</Check>
              <Check checked={form.noquery} onChange={(value) => set("noquery", value)}>Disable ntpq and ntpdc queries</Check>
              <Check checked={form.noserve} onChange={(value) => set("noserve", value)}>Disable all except ntpq and ntpdc queries</Check>
              <Check checked={form.nopeer} onChange={(value) => set("nopeer", value)}>Deny packets that attempt a peer association</Check>
              <Check checked={form.notrap} onChange={(value) => set("notrap", value)}>Deny mode 6 control message trap service</Check>
            </Advanced>
          </Row>
          <Row label="Leap seconds">
            <Advanced label="Show Leap second configuration">
              <p className="small">A leap second file allows NTP to advertise an upcoming leap second addition or subtraction. Normally this is only useful if this server is a stratum 1 time server.</p>
              <textarea aria-label="Leap second configuration" rows={7} value={form.leapsec} onChange={(event) => set("leapsec", event.target.value)} />
              <p className="small">
                <strong>Or</strong>, select a file to upload:{" "}
                <input type="file" aria-label="Leap second file" onChange={async (event) => { const file = event.target.files?.[0]; if (file) set("leapsec", await file.text()); }} />
              </p>
            </Advanced>
          </Row>
          <Row label="Advanced">
            <Advanced label="Show advanced option">
              <textarea aria-label="Custom options" rows={6} value={form.custom_options} onChange={(event) => set("custom_options", event.target.value)} />
              <p className="small">This option will be removed in the future due to being insecure by nature. In the mean time only full administrators are allowed to change this setting. Enter any additional options you would like to add to the network time configuration here, separated by a space or newline.</p>
            </Advanced>
          </Row>
        </fieldset>
        <div className="savebar">
          <span />
          <button type="submit" className="btn primary" disabled={saving}>
            {saving ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />} Save
          </button>
        </div>
      </form>
    </>
  );
}

const GPS_DEFAULTS = {
  Default: { nmea: "0", speed: "0", fudge1: "0.155", fudge2: "", init: "JFBVQlgsNDAsR1NWLDAsMCwwLDAqNTkNCiRQVUJYLDQwLEdMTCwwLDAsMCwwKjVDDQokUFVCWCw0MCxaREEsMCwwLDAsMCo0NA0KJFBVQlgsNDAsVlRHLDAsMCwwLDAqNUUNCiRQVUJYLDQwLEdTViwwLDAsMCwwKjU5DQokUFVCWCw0MCxHU0EsMCwwLDAsMCo0RQ0KJFBVQlgsNDAsR0dBLDAsMCwwLDANCiRQVUJYLDQwLFRYVCwwLDAsMCwwDQokUFVCWCw0MCxSTUMsMCwwLDAsMCo0Ng0KJFBVQlgsNDEsMSwwMDA3LDAwMDMsNDgwMCwwDQokUFVCWCw0MCxaREEsMSwxLDEsMQ0K" },
  Garmin: { nmea: "0", speed: "0", fudge1: "", fudge2: "0.600", init: "JFBHUk1DLCwsLCwsLCwsLDMsLDIsOCo1RQ0KJFBHUk1DMSwsMSwsLCwsLFcsLCwsLCwsKjMwDQokUEdSTU8sLDMqNzQNCiRQR1JNTyxHUFJNQywxKjNEDQokUEdSTU8sR1BHR0EsMSoyMA0KJFBHUk1PLEdQR0xMLDEqMjYNCg==" },
  Generic: { nmea: "0", speed: "0", fudge1: "", fudge2: "0.400", init: "" },
  MediaTek: { nmea: "0", speed: "0", fudge1: "", fudge2: "0.400", init: "JFBNVEsyMjUsMCoyQg0KJFBNVEszMTQsMSwxLDAsMSwwLDAsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDEsMCoyOA0KJFBNVEszMDEsMioyRQ0KJFBNVEszMjAsMCoyRg0KJFBNVEszMzAsMCoyRQ0KJFBNVEszODYsMCoyMw0KJFBNVEszOTcsMCoyMw0KJFBNVEsyNTEsNDgwMCoxNA0K" },
  SiRF: { nmea: "0", speed: "0", fudge1: "", fudge2: "0.704", init: "JFBTUkYxMDMsMDAsMDAsMDEsMDEqMjUNCiRQU1JGMTAzLDAxLDAwLDAxLDAxKjI0DQokUFNSRjEwMywwMiwwMCwwMCwwMSoyNA0KJFBTUkYxMDMsMDMsMDAsMDAsMDEqMjQNCiRQU1JGMTAzLDA0LDAwLDAxLDAxKjI0DQokUFNSRjEwMywwNSwwMCwwMCwwMSoyNA0KJFBTUkYxMDAsMSw0ODAwLDgsMSwwKjBFDQo=" },
  "U-Blox": { nmea: "0", speed: "0", fudge1: "", fudge2: "0.400", init: "JFBVQlgsNDAsR0dBLDEsMSwxLDEsMCwwKjVBDQokUFVCWCw0MCxHTEwsMSwxLDEsMSwwLDAqNUMNCiRQVUJYLDQwLEdTQSwwLDAsMCwwLDAsMCo0RQ0KJFBVQlgsNDAsR1NWLDAsMCwwLDAsMCwwKjU5DQokUFVCWCw0MCxSTUMsMSwxLDEsMSwwLDAqNDcNCiRQVUJYLDQwLFZURywwLDAsMCwwLDAsMCo1RQ0KJFBVQlgsNDAsR1JTLDAsMCwwLDAsMCwwKjVEDQokUFVCWCw0MCxHU1QsMCwwLDAsMCwwLDAqNUINCiRQVUJYLDQwLFpEQSwxLDEsMSwxLDAsMCo0NA0KJFBVQlgsNDAsR0JTLDAsMCwwLDAsMCwwKjREDQokUFVCWCw0MCxEVE0sMCwwLDAsMCwwLDAqNDYNCiRQVUJYLDQwLEdQUSwwLDAsMCwwLDAsMCo1RA0KJFBVQlgsNDAsVFhULDAsMCwwLDAsMCwwKjQzDQokUFVCWCw0MCxUSFMsMCwwLDAsMCwwLDAqNTQNCiRQVUJYLDQxLDEsMDAwNywwMDAzLDQ4MDAsMCoxMw0K" },
  SureGPS: { nmea: "1", speed: "16", fudge1: "", fudge2: "0.407", init: "JFBNVEsyMjUsMCoyQg0KJFBNVEszMTQsMSwxLDAsMSwwLDUsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDEsMCoyRA0KJFBNVEszMDEsMioyRQ0KJFBNVEszOTcsMCoyMw0KJFBNVEsxMDIqMzENCiRQTVRLMzEzLDEqMkUNCiRQTVRLNTEzLDEqMjgNCiRQTVRLMzE5LDAqMjUNCiRQTVRLNTI3LDAuMDAqMDANCiRQTVRLMjUxLDk2MDAqMTcNCg==" },
};
const SPEEDS = [["0", "4800"], ["16", "9600"], ["32", "19200"], ["48", "38400"], ["64", "57600"], ["80", "115200"]];
const NMEA = [["1", "RMC"], ["2", "GGA"], ["4", "GLL"], ["8", "ZDA or ZDG"]];

function nmeaChecksum(text) {
  let sum = 0;
  for (const ch of text) sum ^= ch.charCodeAt(0);
  return sum.toString(16).toUpperCase().padStart(2, "0");
}

function Clock({ kind }) {
  const { data, errors, saving, save } = useLegacy(`/api/ntpd/settings/${kind}`, kind);
  const [form, setForm] = useState(null);
  const [nmeaText, setNmeaText] = useState("");
  const [checksum, setChecksum] = useState('Please click the "Calculate" to get a result.');
  useEffect(() => {
    if (!data?.[kind]) return;
    const p = data[kind];
    setForm({
      type: p.type || "Generic",
      port: p.port ?? "",
      speed: p.speed ?? "0",
      nmea: p.nmea ?? "",
      fudge1: p.fudge1 ?? "",
      fudge2: p.fudge2 ?? "",
      stratum: p.stratum ?? "",
      prefer: !on(p.prefer),
      noselect: on(p.noselect),
      flag1: on(p.flag1),
      flag2: on(p.flag2),
      flag3: on(p.flag3),
      flag4: on(p.flag4),
      subsec: on(p.subsec),
      refid: p.refid ?? "",
      initcmd: p.initcmd ?? "",
    });
  }, [data, kind]);
  if (!form) return <section className="panel"><Skeleton rows={8} /></section>;
  const set = (key, value) => setForm((current) => ({ ...current, [key]: value }));
  const gps = kind === "gps";
  const ports = data.serialports ?? [];
  const nmeaBits = Number(form.nmea) || 0;
  function submit(event) {
    event.preventDefault();
    const box = (flag) => (flag ? "on" : "");
    const post = { port: form.port, fudge1: form.fudge1, stratum: form.stratum, flag2: box(form.flag2), flag3: box(form.flag3), flag4: box(form.flag4), refid: form.refid };
    if (gps) Object.assign(post, { type: form.type, speed: form.speed, nmea: form.nmea, fudge2: form.fudge2, prefer: box(form.prefer), noselect: box(form.noselect), flag1: box(form.flag1), subsec: box(form.subsec), initcmd: form.initcmd });
    save(post);
  }
  return (
    <>
      <LegacyServiceBar name="ntpd" />
      <Errors list={errors} />
      <form className="panel settings" onSubmit={submit}>
        <header className="panel-head">
          <h2>{gps ? "NTP Serial GPS Configuration" : "NTP PPS Configuration"}</h2>
        </header>
        <fieldset>
          {gps ? (
            <Row label="GPS" help="This option allows you to select a predefined configuration. Select Generic if your GPS is not listed. The predefined configurations assume your GPS has already been set to NMEA mode.">
              <select
                aria-label="GPS type"
                value={form.type}
                onChange={(event) => {
                  const type = event.target.value;
                  const preset = GPS_DEFAULTS[type];
                  setForm((current) => ({ ...current, type, ...(preset ? { nmea: preset.nmea, speed: preset.speed, fudge1: preset.fudge1, fudge2: preset.fudge2, initcmd: preset.init ? atob(preset.init) : "" } : {}) }));
                }}
              >
                {["Generic", "Default", "Garmin", "MediaTek", "SiRF", "U-Blox", "SureGPS", "Custom"].map((type) => (
                  <option key={type}>{type}</option>
                ))}
              </select>
            </Row>
          ) : null}
          {ports.length ? (
            <Row label="Serial port" help={gps ? "All serial ports are listed, be sure to pick the port with the GPS attached. Note: A higher baud rate is generally only helpful if the GPS is sending too many sentences. It is recommended to configure the GPS to send only one sentence at a baud rate of 4800 or 9600." : "All serial ports are listed, be sure to pick the port with the PPS source attached."}>
              <select aria-label="Serial port" value={form.port} onChange={(event) => set("port", event.target.value)}>
                <option value="">none</option>
                {ports.map((port) => (
                  <option key={port}>{port}</option>
                ))}
              </select>
              {gps ? <p className="small">Serial port baud rate.</p> : null}
              {gps ? (
                <select aria-label="Baud rate" value={form.speed || "0"} onChange={(event) => set("speed", event.target.value)}>
                  {SPEEDS.map(([value, label]) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                </select>
              ) : null}
            </Row>
          ) : null}
          {gps ? (
            <Row label="NMEA sentences" help="By default NTP will listen for all supported NMEA sentences. Here one or more sentences to listen for may be specified.">
              {/* #gpsnmea: "All" (0) is an option of its own, selected when nothing is set;
                  the hidden "nmea" field is the sum of the selected values. */}
              <MultiSelect
                label="All"
                options={[["0", "All"], ...NMEA]}
                value={nmeaBits ? NMEA.filter(([bit]) => nmeaBits & Number(bit)).map(([bit]) => bit) : ["0"]}
                onChange={(bits) => set("nmea", String(bits.reduce((sum, bit) => sum | Number(bit), 0)))}
              />
            </Row>
          ) : null}
          <Row label={gps ? "Fudge time 1 (seconds)" : "Fudge time (seconds)"} help={gps ? "Fudge time 1 is used to specify the GPS PPS signal offset (default: 0.0)." : "Fudge time is used to specify the PPS signal offset from the actual second such as the transmission delay between the transmitter and the receiver. (default: 0.0)."}>
            <input aria-label="Fudge time 1" value={form.fudge1} onChange={(event) => set("fudge1", event.target.value)} />
          </Row>
          {gps ? (
            <Row label="Fudge time 2 (seconds)" help="Fudge time 2 is used to specify the GPS time offset (default: 0.0).">
              <input aria-label="Fudge time 2" value={form.fudge2} onChange={(event) => set("fudge2", event.target.value)} />
            </Row>
          ) : null}
          <Row label="Stratum" help={`(0-16) This may be used to change the ${gps ? "GPS" : "PPS"} Clock stratum (default: 0).`}>
            <input aria-label="Stratum" value={form.stratum} onChange={(event) => set("stratum", event.target.value)} />
          </Row>
          <Row label="Flags" help={gps ? undefined : "Normally there should be no need to change these options from the defaults."}>
            {gps ? (
              <>
                <p className="small">Normally there should be no need to change these options from the defaults.</p>
                <Check checked={form.prefer} onChange={(value) => setForm((current) => ({ ...current, prefer: value, noselect: !value }))}>NTP should prefer this clock (default: enabled).</Check>
                <Check checked={form.noselect} onChange={(value) => setForm((current) => ({ ...current, noselect: value, prefer: !value }))}>NTP should not use this clock, it will be displayed for reference only (default: disabled).</Check>
                <Check checked={form.flag1} onChange={(value) => set("flag1", value)}>Enable PPS signal processing (default: enabled).</Check>
              </>
            ) : null}
            <Check checked={form.flag2} onChange={(value) => set("flag2", value)}>Enable falling edge PPS signal processing (default: rising edge).</Check>
            <Check checked={form.flag3} onChange={(value) => set("flag3", value)}>{gps ? "Enable kernel PPS clock discipline (default: enabled)." : "Enable kernel PPS clock discipline (default: disabled)."}</Check>
            <Check checked={form.flag4} onChange={(value) => set("flag4", value)}>{gps ? "Obscure location in timestamp (default: unobscured)." : "Record a timestamp once for each second, useful for constructing Allan deviation plots (default: disabled)."}</Check>
            {gps ? <Check checked={form.subsec} onChange={(value) => set("subsec", value)}>Log the sub-second fraction of the received time stamp (default: Not logged).</Check> : null}
          </Row>
          <Row label="Clock ID" help={`(1 to 4 characters) This may be used to change the ${gps ? "GPS" : "PPS"} Clock ID (default: ${gps ? "GPS" : "PPS"}).`}>
            <input aria-label="Clock ID" value={form.refid} onChange={(event) => set("refid", event.target.value)} />
          </Row>
          {gps ? (
            <Row label="GPS Initialization">
              <Advanced label="Show GPS Initialization commands">
                <textarea aria-label="GPS initialization commands" rows={7} value={form.initcmd} onChange={(event) => set("initcmd", event.target.value)} />
                <p className="small">Note: Commands entered here will be sent to the GPS during initialization. Please read and understand your GPS documentation before making any changes here.</p>
                <p className="small"><strong>NMEA checksum calculator</strong> Enter the text between &quot;$&quot; and &quot;*&quot; of a NMEA command string.</p>
                <div className="services-toolbar">
                  <input aria-label="NMEA string" value={nmeaText} onChange={(event) => setNmeaText(event.target.value)} />
                  <button type="button" className="btn small" onClick={() => setChecksum(nmeaChecksum(nmeaText))}>Calculate</button>
                  <span>Checksum: {checksum}</span>
                </div>
              </Advanced>
            </Row>
          ) : null}
        </fieldset>
        <p className="services-note">
          {gps
            ? "A GPS connected via a serial port may be used as a reference clock for NTP. If the GPS also supports PPS and is properly configured, and connected, that GPS may also be used as a Pulse Per Second clock reference. NOTE: a USB GPS may work, but is not recommended due to USB bus timing issues."
            : "Devices with a Pulse Per Second output such as radios that receive a time signal from DCF77 (DE), JJY (JP), MSF (GB) or WWVB (US) may be used as a PPS reference for NTP. A serial GPS may also be used, but the serial GPS driver would usually be the better option. A PPS signal only provides a reference to the change of a second, so at least one other source to number the seconds is required."}
        </p>
        <p className="services-note">
          {gps ? (
            <>For the best results, NTP should have at least three sources of time. So it is best to configure at least 2 servers under <a href="#/services_ntpd.php">Services: Network Time</a> to minimize clock drift if the GPS data is not valid over time. Otherwise ntpd may only use values from the unsynchronized local clock when providing time to clients.</>
          ) : (
            <><strong>Note:</strong> At least 3 additional time sources should be configured under <a href="#/services_ntpd.php">Services: NTP</a> to reliably supply the time of each PPS pulse.</>
          )}
        </p>
        <div className="savebar">
          <span />
          <button type="submit" className="btn primary" disabled={saving}>
            {saving ? <LoaderCircle size={15} className="spin" /> : <Save size={15} />} Save
          </button>
        </div>
      </form>
    </>
  );
}

export const NtpGps = () => <Clock kind="gps" />;
export const NtpPps = () => <Clock kind="pps" />;
