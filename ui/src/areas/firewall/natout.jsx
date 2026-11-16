// Firewall: NAT: Outbound — the legacy firewall_nat_out.php / firewall_nat_out_edit.php that
// 26.7 still ships (listed in the menu only while legacy rules exist), and the Migration
// assistant (/ui/firewall/migration) that exports those rules for Source NAT.
// The edit page opens as a dialog over the list; /firewall_nat_out_edit.php?id=|dup= opens it too.
import { useEffect, useMemo, useState, useTransition } from "react";
import { ArrowLeft, BookOpen, Check as CheckIcon, CheckSquare, CopyPlus, FileSpreadsheet, List, LoaderCircle, Pencil, Play, Plus, Square, Trash2, Upload } from "lucide-react";
import { Modal, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { go, leaveLegacy, useRouteParts } from "../../lib/router.js";
import { MultiSelect, useApi } from "./kit.jsx";
import { Check, Row } from "./settings.jsx";
import "./schedule/schedule.css";
import "./nat/nat.css";

const API = "/api/firewall/nat_out";
const EDIT_PATH = "/firewall_nat_out_edit.php";
const LIST_PATH = "/firewall_nat_out.php";
const CATEGORY_STORE = "firewall.selected.categories";


const MODES = [
  ["automatic", "Automatic outbound NAT rule generation", "(no manual rules can be used)"],
  ["hybrid", "Hybrid outbound NAT rule generation", "(automatically generated rules are applied after manual rules)"],
  ["advanced", "Manual outbound NAT rule generation", "(no automatic rules are being generated)"],
  ["disabled", "Disable outbound NAT rule generation", "(outbound NAT is disabled)"],
];

function Ask({ title, message, onYes, onClose }) {
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>No</button>
          <button type="button" className="btn danger" onClick={() => { onYes(); onClose(); }}>Yes</button>
        </>
      }
    >
      <p>{message}</p>
    </Modal>
  );
}

function Net({ cell }) {
  if (!cell) return null;
  return (
    <>
      {cell.not ? "!" : ""}
      {cell.alias ? (
        <>
          <span className="fw-alias" title={cell.description}>{cell.value}</span>{" "}
          <a href={`#/ui/firewall/alias/index/${encodeURIComponent(cell.value)}`} title="edit alias" aria-label="edit alias"><List size={13} /></a>
        </>
      ) : cell.label}
    </>
  );
}

function Port({ cell }) {
  if (!cell) return null;
  return (
    <>
      {cell.prefix}
      {cell.alias ? (
        <>
          <span className="fw-alias" title={cell.description}>{cell.label}</span>{" "}
          <a href={`#/ui/firewall/alias/index/${encodeURIComponent(cell.value)}`} title="edit alias" aria-label="edit alias"><List size={13} /></a>
        </>
      ) : cell.label}
    </>
  );
}

function NatAddress({ cell }) {
  if (cell.nonat) return <i>NO NAT</i>;
  if (cell.alias) {
    return (
      <>
        <span className="fw-alias" title={cell.description ?? ""}>{cell.label}</span>{" "}
        <a href={`#/ui/firewall/alias/index/${encodeURIComponent(cell.value)}`} title="edit alias" aria-label="edit alias"><List size={13} /></a>
      </>
    );
  }
  return cell.label;
}

// ---------------------------------------------------------------- list

export function NatOutbound() {
  const toast = useToast();
  const { data, reload } = useApi(`${API}/get`);
  const [mode, setMode] = useState(null);
  const [picked, setPicked] = useState(() => new Set());
  const [editing, setEditing] = useState(null);
  const [ask, setAsk] = useState(null);
  // hook_firewall_categories(): every category from search_item/1 (its first row is
  // "(No Category)"); the pick survives in sessionStorage like the legacy pages'.
  const [categories, setCategoriesState] = useState(() => {
    try {
      return window.sessionStorage.getItem(CATEGORY_STORE) ?? "";
    } catch {
      return "";
    }
  });
  const setCategories = (next) => {
    setCategoriesState(next);
    try {
      window.sessionStorage.setItem(CATEGORY_STORE, next);
    } catch {
      // storage unavailable: the pick lasts for this page only
    }
  };
  const [catRows, setCatRows] = useState([]);
  const [pending, start] = useTransition();
  const linked = useRouteParts();

  useEffect(() => {
    postJson("/api/firewall/category/search_item/1", {})
      .then((result) => setCatRows(result?.rows ?? []))
      .catch(() => setCatRows([]));
  }, []);

  useEffect(() => {
    if (data?.mode) setMode(data.mode);
  }, [data?.mode]);

  // firewall_nat_out_edit.php[?id=N|dup=N]: the edit page, here as the dialog over the list.
  useEffect(() => {
    if (linked.path !== EDIT_PATH) return;
    const id = linked.query.get("id");
    const dup = linked.query.get("dup");
    setEditing(dup !== null ? { dup } : id !== null ? { id } : {});
  }, [linked]);

  const closeEditor = () => {
    setEditing(null);
    leaveLegacy(EDIT_PATH, LIST_PATH);
  };

  if (!data || mode === null) return <section className="panel"><div className="skeleton"><span /><span /><span /></div></section>;

  const rules = data.rules ?? [];
  const ignored = data.mode === "disabled" || data.mode === "automatic";
  const catsOf = (rule) => (rule.category ?? "").split(",");
  const usage = {};
  rules.forEach((rule) => catsOf(rule).forEach((item) => { usage[item] = (usage[item] ?? 0) + 1; }));
  const colorOf = Object.fromEntries(catRows.filter((row) => row.color).map((row) => [row.name, row.color]));
  // The bearer-token client gets the names raw (PHP's jQuery side un-escapes them first).
  const catOptions = catRows.map((row) => ({ key: row.name, label: usage[row.name] !== undefined ? `${row.name} (${usage[row.name]})` : row.name }));
  const noCategory = catOptions[0]?.key;
  const wanted = categories ? categories.split(",").filter((c) => catOptions.some((opt) => opt.key === c)) : [];
  const picks = (rule) => catsOf(rule).some((item) => wanted.includes(item) || (item === "" && wanted.includes(noCategory)));
  const shown = wanted.length ? rules.filter(picks) : rules;

  const call = (url, body, after) =>
    start(async () => {
      const result = await postJson(url, body ?? {});
      if (result?.result === "failed") toast(failure(result, "The change was refused."), "bad");
      setPicked(new Set());
      after?.(result);
      reload();
    });
  const selected = [...picked];

  return (
    <>
      {data.dirty ? (
        <div className="apply-banner" role="alert">
          <span>The NAT configuration has been changed. You must apply the changes in order for them to take effect.</span>
          <button type="button" className="btn primary" disabled={pending} onClick={() => call(`${API}/apply`, {}, () => toast("Changes applied."))}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Apply changes
          </button>
        </div>
      ) : null}
      <form className="panel fw-settings-group" onSubmit={(event) => { event.preventDefault(); call(`${API}/set_mode`, { mode }); }}>
        <h2>Mode</h2>
        <div className="fw-section fw-modes">
          {MODES.map(([value, title, note]) => (
            <label key={value} className="fw-mode">
              <input type="radio" name="mode" value={value} checked={mode === value} onChange={() => setMode(value)} />
              <span><strong>{title}</strong><br /><strong>{note}</strong></span>
            </label>
          ))}
        </div>
        <div className="fw-section"><button type="submit" className="btn primary" disabled={pending}>Save</button></div>
      </form>

      {data.mode === "advanced" || data.mode === "hybrid" ? (
        <section className="panel grid">
          <header className="panel-head">
            <h2>Manual rules</h2>
            <div className="grow" />
            {catOptions.length ? (
              <span className="fw-catfilter">
                <MultiSelect id="fw-natout-category" value={wanted.join(",")} options={catOptions} onChange={setCategories} placeholder="Select category" />
              </span>
            ) : null}
          </header>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th className="pick"><input type="checkbox" aria-label="Select all" checked={shown.length > 0 && shown.every((r) => picked.has(r.id))} onChange={(e) => setPicked(e.target.checked ? new Set(shown.map((r) => r.id)) : new Set())} /></th>
                  <th />
                  <th>Interface</th>
                  <th>Source</th>
                  <th>Source Port</th>
                  <th>Destination</th>
                  <th>Destination Port</th>
                  <th>NAT Address</th>
                  <th>NAT Port</th>
                  <th>Static Port</th>
                  <th>Description</th>
                  <th className="actions fw-nowrap">
                    <button type="button" className="icon" title="Add" aria-label="Add" onClick={() => setEditing({})}><Plus size={15} /></button>
                    {rules.length ? (
                      <>
                        <button type="button" className="icon" title="Move selected rules to end" aria-label="Move selected rules to end" disabled={!picked.size} onClick={() => call(`${API}/move_rule/${rules.length}`, { rules: selected })}><ArrowLeft size={15} /></button>
                        <button type="button" className="icon danger" title="Delete selected" aria-label="Delete selected" disabled={!picked.size} onClick={() => setAsk({ title: "Nat Outbound", message: "Do you really want to delete the selected rules?", onYes: () => call(`${API}/del_rules`, { rules: selected }) })}><Trash2 size={15} /></button>
                        <button type="button" className="icon" title="Enable selected" aria-label="Enable selected" disabled={!picked.size} onClick={() => setAsk({ title: "Rules", message: "Enable selected rules?", onYes: () => call(`${API}/toggle_rules`, { rules: selected, enabled: "1" }) })}><CheckSquare size={15} /></button>
                        <button type="button" className="icon" title="Disable selected" aria-label="Disable selected" disabled={!picked.size} onClick={() => setAsk({ title: "Rules", message: "Disable selected rules?", onYes: () => call(`${API}/toggle_rules`, { rules: selected, enabled: "0" }) })}><Square size={15} /></button>
                      </>
                    ) : null}
                  </th>
                </tr>
              </thead>
              <tbody>
                {shown.map((rule) => (
                  <tr key={rule.id} className={ignored || rule.disabled ? "fw-row-disabled" : ""} onDoubleClick={() => setEditing({ id: rule.id })}>
                    <td className="pick"><input type="checkbox" aria-label="Select rule" checked={picked.has(rule.id)} onChange={() => setPicked((current) => { const next = new Set(current); next.has(rule.id) ? next.delete(rule.id) : next.add(rule.id); return next; })} /></td>
                    <td>
                      {ignored ? (
                        <span title="All manual rules are being ignored"><Play size={15} className="faint" /></span>
                      ) : (
                        <button type="button" className="icon" title={rule.disabled ? "Enable" : "Disable"} aria-label={rule.disabled ? "Enable" : "Disable"} onClick={() => call(`${API}/toggle_rule/${rule.id}`)}>
                          <Play size={15} className={rule.disabled ? "faint" : "yes"} />
                        </button>
                      )}
                    </td>
                    <td>{rule.interface}</td>
                    <td className="mono"><Net cell={rule.source} /></td>
                    <td className="mono"><Port cell={rule.sourceport} /></td>
                    <td className="mono"><Net cell={rule.destination} /></td>
                    <td className="mono"><Port cell={rule.dstport} /></td>
                    <td className="mono"><NatAddress cell={rule.nat_address} /></td>
                    <td className="mono">{rule.natport}</td>
                    <td>{rule.staticnatport}</td>
                    <td className="rule-description">
                      {rule.descr}
                      {catsOf(rule).filter((item) => colorOf[item]).map((item) => (
                        <span key={item} className="fw-catdot" title={item} style={{ background: `#${colorOf[item]}` }} />
                      ))}
                    </td>
                    <td className="actions fw-nowrap">
                      <button type="button" className="icon" title="Move selected rules before this rule" aria-label="Move selected rules before this rule" disabled={!picked.size} onClick={() => call(`${API}/move_rule/${rule.id}`, { rules: selected })}><ArrowLeft size={15} /></button>
                      <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => setEditing({ id: rule.id })}><Pencil size={15} /></button>
                      <button type="button" className="icon danger" title="Delete" aria-label="Delete" onClick={() => setAsk({ title: "Nat Outbound", message: "Do you really want to delete this rule?", onYes: () => call(`${API}/del_rule/${rule.id}`) })}><Trash2 size={15} /></button>
                      <button type="button" className="icon" title="Clone" aria-label="Clone" onClick={() => setEditing({ dup: rule.id })}><CopyPlus size={15} /></button>
                    </td>
                  </tr>
                ))}
              </tbody>
              <tfoot>
                <tr><td><Play size={14} className="yes" /></td><td colSpan={11}>Enabled rule</td></tr>
                <tr><td><Play size={14} className="faint" /></td><td colSpan={11}>Disabled rule</td></tr>
              </tfoot>
            </table>
          </div>
        </section>
      ) : null}

      {data.mode === "automatic" || data.mode === "hybrid" ? (
        <section className="panel grid">
          <header className="panel-head"><h2>Automatic rules</h2></header>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th />
                  <th>Interface</th>
                  <th>Source Networks</th>
                  <th>Source Port</th>
                  <th>Destination</th>
                  <th>Destination Port</th>
                  <th>NAT Address</th>
                  <th>NAT Port</th>
                  <th>Static Port</th>
                  <th>Description</th>
                </tr>
              </thead>
              <tbody>
                {(data.automatic ?? []).map((row, index) => (
                  <tr key={index}>
                    <td><span title="automatic outbound nat"><Play size={15} className="yes" /></span></td>
                    <td>{row.interface}</td>
                    <td>{row.source}</td>
                    <td>{row.sourceport}</td>
                    <td>{row.destination}</td>
                    <td>{row.dstport}</td>
                    <td>{row.nat_address}</td>
                    <td>{row.natport}</td>
                    <td>{row.staticnatport}</td>
                    <td>{row.descr}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      ) : null}

      {editing ? <NatOutEdit target={editing} onClose={closeEditor} onSaved={() => { closeEditor(); reload(); }} /> : null}
      {ask ? <Ask {...ask} onClose={() => setAsk(null)} /> : null}
    </>
  );
}

// ---------------------------------------------------------------- edit

const POOL = [
  ["", "Default"],
  ["round-robin", "Round Robin"],
  ["round-robin sticky-address", "Round Robin with Sticky Address"],
  ["random", "Random"],
  ["random sticky-address", "Random with Sticky Address"],
  ["source-hash", "Source Hash"],
  ["bitmask", "Bitmask"],
];
const MASKS = Array.from({ length: 128 }, (_, i) => String(128 - i));

function NatOutEdit({ target, onClose, onSaved }) {
  const [data, setData] = useState(null);
  const [form, setForm] = useState(null);
  const [errors, setErrors] = useState([]);
  const [allHelp, setAllHelp] = useState(false);
  const [pending, start] = useTransition();
  useEffect(() => {
    const url = target.dup !== undefined ? `${API}/get_rule?dup=${encodeURIComponent(target.dup)}` : target.id !== undefined ? `${API}/get_rule/${encodeURIComponent(target.id)}` : `${API}/get_rule`;
    getJson(url).then((result) => {
      setData(result);
      // Checkboxes as the PHP form posts them: value="yes" (or "on" without a value), unchecked absent ("").
      const POSTS = { disabled: "yes", log: "yes", nosync: "yes", source_not: "yes", destination_not: "yes", nonat: "on", staticnatport: "on" };
      const rule = Object.fromEntries(Object.entries(result?.rule ?? {}).map(([k, v]) => {
        if (k in POSTS) return [k, v === true || (typeof v === "string" && v !== "" && v !== "0") ? POSTS[k] : ""];
        return [k, v === null ? "" : v];
      }));
      setForm(rule);
    });
  }, [target]);
  const opts = data?.options;
  const network = useMemo(() => new Set([...(opts?.network_aliases ?? []), ...(opts?.networks ?? []).map(([k]) => k)]), [opts]);
  if (!form) return <Modal title="Edit Advanced Outbound NAT entry" onClose={onClose}><div className="skeleton"><span /><span /></div></Modal>;
  const set = (key) => (value) => setForm((current) => ({ ...current, [key]: value }));
  const flag = (key) => form[key] !== "" && form[key] !== false && form[key] !== null && form[key] !== undefined;

  const netControl = (key, maskKey, label) => {
    const single = !network.has(form[key]);
    return (
      <div className="fw-inline fw-netsel">
        <select aria-label={label} value={single ? "__single" : form[key]} onChange={(e) => set(key)(e.target.value === "__single" ? "" : e.target.value)}>
          <option value="__single">Single host or Network</option>
          <optgroup label="Aliases">{opts.network_aliases.map((a) => <option key={a} value={a}>{a}</option>)}</optgroup>
          <optgroup label="Networks">{opts.networks.map(([k, v]) => <option key={k} value={k}>{v}</option>)}</optgroup>
        </select>
        {single ? (
          <>
            <input aria-label={`${label} address`} value={form[key]} onChange={(e) => set(key)(e.target.value)} />
            /
            <select aria-label={`${label} mask`} value={String(form[maskKey] ?? "")} onChange={(e) => set(maskKey)(e.target.value)}>
              {MASKS.map((m) => <option key={m} value={m}>{m}</option>)}
            </select>
          </>
        ) : null}
      </div>
    );
  };
  const portControl = (key, label) => {
    const known = form[key] === "" || opts.port_aliases.includes(form[key]) || opts.wellknown.some(([k]) => k === form[key]);
    return (
      <div className="fw-inline">
        <select aria-label={label} value={known ? form[key] : "__other"} onChange={(e) => set(key)(e.target.value === "__other" ? " " : e.target.value)}>
          <option value="__other">(other)</option>
          <optgroup label="Aliases">{opts.port_aliases.map((a) => <option key={a} value={a}>{a}</option>)}</optgroup>
          <optgroup label="Well-known ports">
            <option value="">any</option>
            {opts.wellknown.map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </optgroup>
        </select>
        {!known ? <input aria-label={`${label} value`} value={String(form[key]).trimStart()} onChange={(e) => set(key)(e.target.value)} /> : null}
      </div>
    );
  };
  const translateKnown = form.targetip === "" || opts.translate.some(([k]) => k === form.targetip);

  function save(event) {
    event.preventDefault();
    start(async () => {
      const rule = { ...form, sourceport: String(form.sourceport ?? "").trim(), dstport: String(form.dstport ?? "").trim(), targetip: String(form.targetip ?? "").trim() };
      const url = data.id !== null && data.id !== undefined ? `${API}/set_rule/${data.id}` : `${API}/add_rule`;
      const result = await postJson(url, { rule, after: data.after ?? "" });
      if (result?.result === "saved") onSaved();
      else setErrors(result?.errors ?? [failure(result, "Save failed.")]);
    });
  }

  // date(gettext('n/j/y H:i:s'), ...)
  const revision = (entry) => {
    if (!entry) return "";
    const d = new Date(Number(entry.time) * 1000);
    const pad = (n) => String(n).padStart(2, "0");
    return `${d.getMonth() + 1}/${d.getDate()}/${String(d.getFullYear()).slice(2)} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())} (${entry.username})`;
  };
  return (
    <Modal
      title="Edit Advanced Outbound NAT entry"
      wide
      onClose={onClose}
      footer={
        <>
          <Check value={allHelp} onChange={setAllHelp} text="full help" />
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="submit" form="fw-natout-edit" className="btn primary" disabled={pending}>Save</button>
        </>
      }
    >
      <form id="fw-natout-edit" className="dialog-form" onSubmit={save}>
        {errors.length ? <div className="notice bad"><p>The following input errors were detected:</p><ul>{errors.map((e) => <li key={e}>{e}</li>)}</ul></div> : null}
        <Row label="Disabled" allHelp={allHelp} help="Set this option to disable this rule without removing it from the list."><Check value={flag("disabled")} onChange={(on) => set("disabled")(on ? "yes" : "")} text="Disable this rule" /></Row>
        <Row label="Do not NAT" allHelp={allHelp} help="Enabling this option will disable NAT for traffic matching this rule and stop processing Outbound NAT rules. Hint: in most cases, you won't use this option."><Check value={flag("nonat")} onChange={(on) => set("nonat")(on ? "on" : "")} /></Row>
        <Row label="Interface" allHelp={allHelp} help="Choose which interface this rule applies to. Hint: in most cases, you'll want to use WAN here">
          <select value={form.interface} onChange={(e) => set("interface")(e.target.value)}>
            {opts.interfaces.map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
        </Row>
        <Row label="TCP/IP Version" allHelp={allHelp} help="Select the Internet Protocol version this rule applies to">
          <select value={form.ipprotocol} onChange={(e) => set("ipprotocol")(e.target.value)}>
            <option value="inet">IPv4</option>
            <option value="inet6">IPv6</option>
          </select>
        </Row>
        <Row label="Protocol" allHelp={allHelp} help="Choose which IP protocol this rule should match. Hint: in most cases, you should specify TCP here.">
          <select value={form.protocol} onChange={(e) => set("protocol")(e.target.value)}>
            {opts.protocols.map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
        </Row>
        <Row label="Source invert" allHelp={allHelp} help="Use this option to invert the sense of the match."><Check value={flag("source_not")} onChange={(on) => set("source_not")(on ? "yes" : "")} /></Row>
        <Row label="Source address" allHelp={allHelp} help="Enter the source network for the outbound NAT mapping.">{netControl("source", "source_subnet", "Source address")}</Row>
        <Row label="Source port" allHelp={allHelp} help="(leave blank for any)">{portControl("sourceport", "Source port")}</Row>
        <Row label="Destination invert" allHelp={allHelp} help="Use this option to invert the sense of the match."><Check value={flag("destination_not")} onChange={(on) => set("destination_not")(on ? "yes" : "")} /></Row>
        <Row label="Destination address" allHelp={allHelp} help="Enter the destination network for the outbound NAT mapping.">{netControl("destination", "destination_subnet", "Destination address")}</Row>
        <Row label="Destination port" allHelp={allHelp} help="(leave blank for any)">{portControl("dstport", "Destination port")}</Row>
        <Row label="Translation / target" allHelp={allHelp} help="Packets matching this rule will be mapped to the IP address given here. If you want this rule to apply to another IP address rather than the IP address of the interface chosen above, select it here (you will need to define Virtual IP addresses on the interface first).">
          <div className="fw-inline fw-netsel">
            <select aria-label="Translation / target" value={translateKnown ? form.targetip : "__single"} onChange={(e) => set("targetip")(e.target.value === "__single" ? " " : e.target.value)}>
              <option value="">Interface address</option>
              <option value="__single">Single host or Network</option>
              {opts.translate.map(([k, v]) => <option key={k} value={k}>{v}</option>)}
            </select>
            {!translateKnown ? (
              <>
                <input aria-label="Translation address" value={String(form.targetip).trimStart()} onChange={(e) => set("targetip")(e.target.value)} />
                /
                <select aria-label="Translation mask" value={String(form.targetip_subnet || "32")} onChange={(e) => set("targetip_subnet")(e.target.value)}>
                  {MASKS.map((m) => <option key={m} value={m}>{m}</option>)}
                </select>
              </>
            ) : null}
          </div>
        </Row>
        <Row label="Log" allHelp={allHelp} help="Hint: the firewall has limited local log space. Don't turn on logging for everything. If you want to do a lot of logging, consider using a remote syslog server."><Check value={flag("log")} onChange={(on) => set("log")(on ? "yes" : "")} text="Log packets that are handled by this rule" /></Row>
        <Row label="Translation / port:" allHelp={allHelp} help="Enter the source port for the outbound NAT mapping."><input value={form.natport} onChange={(e) => set("natport")(e.target.value)} /></Row>
        <Row label="Static-port:"><Check value={flag("staticnatport")} onChange={(on) => set("staticnatport")(on ? "on" : "")} /></Row>
        <Row label="Pool Options:" allHelp={allHelp} help="Only Round Robin types work with Host Aliases. Any type can be used with a Subnet. Round Robin: Loops through the translation addresses. Random: Selects an address from the translation address pool at random. Source Hash: Uses a hash of the source address to determine the translation address, ensuring that the redirection address is always the same for a given source. Optionally provide a Source Hash Key to make it persist when the ruleset is reloaded. Must be 0x followed by 32 hexadecimal digits. Bitmask: Applies the subnet mask and keeps the last portion identical; 10.0.1.50 -> x.x.x.50. Sticky Address: The Sticky Address option can be used with the Random and Round Robin pool types to ensure that a particular source address is always mapped to the same translation address.">
          <select value={form.poolopts} onChange={(e) => set("poolopts")(e.target.value)}>
            {POOL.map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
          {form.poolopts === "source-hash" ? <input placeholder="Source Hash Key" aria-label="Source Hash Key" value={form.poolopts_sourcehashkey} onChange={(e) => set("poolopts_sourcehashkey")(e.target.value)} style={{ marginTop: 6 }} /> : null}
        </Row>
        <Row label="Set local tag" allHelp={allHelp} help="You can mark a packet matching this rule and use this mark to match on other NAT/filter rules."><input value={form.tag} onChange={(e) => set("tag")(e.target.value)} /></Row>
        <Row label="Match local tag" allHelp={allHelp} help="You can match packet on a mark placed before on another rule."><input value={form.tagged} onChange={(e) => set("tagged")(e.target.value)} /></Row>
        <Row label="No XMLRPC Sync" allHelp={allHelp} help="Hint: This prevents the rule on Master from automatically syncing to other CARP members. This does NOT prevent the rule from being overwritten on Slave."><Check value={flag("nosync")} onChange={(on) => set("nosync")(on ? "yes" : "")} /></Row>
        <Row label="Category" allHelp={allHelp} help="You may enter or select a category here to group firewall rules (not parsed).">
          <MultiSelect id="fw-natout-cat" allowNew value={(form.category ?? []).join(",")} options={opts.categories.map((c) => ({ key: c, label: c }))} onChange={(value) => set("category")(value ? value.split(",") : [])} />
        </Row>
        <Row label="Description" allHelp={allHelp} help="You may enter a description here for your reference (not parsed)."><input value={form.descr} onChange={(e) => set("descr")(e.target.value)} /></Row>
        {data.created || data.updated ? (
          <>
            <h3 className="dialog-header">Rule Information</h3>
            {data.created ? <Row label="Created"><p className="field-static">{revision(data.created)}</p></Row> : null}
            {data.updated ? <Row label="Updated"><p className="field-static">{revision(data.updated)}</p></Row> : null}
          </>
        ) : null}
      </form>
    </Modal>
  );
}

// ---------------------------------------------------------------- migration assistant

const RULES_TEXT = `To switch from the legacy rules to the new rules interface, a migration is needed.
As this can be a risky operation, manual intervention is required.

This module assists you in moving your rules to the new application and offers pointers to
various components available to guide you through the process.

When using a ZFS based setup, you can use snapshots to revert back to the old situation when accidents happen.
The other option is to use configuration history to undo changes or backup your configuration [1].

To prevent being locked out during the process, do not disable the anti-lockout rule and access the machine
via your LAN interface [2].

With all preparations in place, we can export the rules into a format our new rules interface understands [3].

{tip} Use a tool like Microsoft Excel to inspect and modify rules in the CSV file before importing them or when certain validations fail.

Now we can import the existing rules into the new user interface [4].

After validating the rules are as expected, you can remove all legacy rules via [5] which forwards you to the new rules page after completion.`;

const OUTBOUND_TEXT = `To switch from the legacy outbound NAT rules to the new Source NAT rules interface, a migration is needed.
As this can be a risky operation, manual intervention is required.

This module assists you in exporting legacy outbound NAT rules into a format the new Source NAT rules interface understands.

When using a ZFS based setup, you can use snapshots to revert back to the old situation when accidents happen.
The other option is to use configuration history to undo changes or backup your configuration [1].

With all preparations in place, you can export the legacy outbound NAT rules [2].

{tip} Use a tool like Microsoft Excel to inspect and modify rules in the CSV file before importing them or when certain validations fail.

Now you can import the exported rules into the new Source NAT user interface [3].

After validating the imported rules, review the configured Source NAT mode in the new interface and apply the firewall configuration.`;

function Docs() {
  return (
    <li>
      <BookOpen size={15} /> <a target="_new" href="https://docs.opnsense.org/manual/snapshots.html">Snapshots</a> /{" "}
      <a target="_new" href="https://docs.opnsense.org/manual/backups.html#history">Configuration history</a>
    </li>
  );
}

export function FirewallMigration() {
  const { data: rules } = useApi("/api/firewall/migration/count_rules", { method: "POST" });
  const { data: outbound } = useApi("/api/firewall/migration/count_outbound", { method: "POST" });
  const [tab, setTab] = useState(null);
  const [ask, setAsk] = useState(null);
  const [busy, setBusy] = useState(false);
  const hasRules = rules?.status === "ok" && rules.count > 0;
  const hasOutbound = outbound?.status === "ok" && outbound.count > 0;
  const active = tab ?? (hasRules ? "rules" : hasOutbound ? "outbound" : null);
  const flush = (url, to) =>
    setAsk({
      title: "Flush",
      message: url.endsWith("flush") ? "Are you sure you want to remove all legacy firewall rules." : "Are you sure you want to remove all legacy outbound NAT rules.",
      onYes: async () => {
        setBusy(true);
        const result = await postJson(url, {}).catch(() => null);
        setBusy(false);
        if (result?.status === "ok") go(to);
      },
    });
  return (
    <>
      <nav className="tabs services-tabs" role="tablist" aria-label="Migration">
        {hasRules ? <button type="button" role="tab" aria-selected={active === "rules"} className={active === "rules" ? "active" : ""} onClick={() => setTab("rules")}>Firewall rules</button> : null}
        {hasOutbound ? <button type="button" role="tab" aria-selected={active === "outbound"} className={active === "outbound" ? "active" : ""} onClick={() => setTab("outbound")}>Outbound NAT rules</button> : null}
      </nav>
      {active ? (
        <section className="panel">
          <pre className="fw-migration-text">{active === "rules" ? RULES_TEXT : OUTBOUND_TEXT}</pre>
          <ol className="fw-migration-steps">
            <Docs />
            {active === "rules" ? (
              <>
                <li><CheckIcon size={15} /> <a target="_new" href="#/system_advanced_firewall.php">Do not disable anti-lockout in advanced settings</a></li>
                <li><FileSpreadsheet size={15} /> <a href="/api/firewall/migration/download_rules">Export current rules</a> <span className="tag">{rules.count}</span></li>
                <li><Upload size={15} /> <a target="_new" href="#/ui/firewall/filter">Import rules using the button in the grid footer</a></li>
                <li><Trash2 size={15} /> <a href="#" onClick={(e) => { e.preventDefault(); flush("/api/firewall/migration/flush", "/ui/firewall/filter"); }}>Remove all legacy firewall rules</a> {busy ? <LoaderCircle size={14} className="spin" /> : null}</li>
              </>
            ) : (
              <>
                <li><FileSpreadsheet size={15} /> <a href="/api/firewall/migration/download_outbound">Export legacy outbound NAT rules</a> <span className="tag">{outbound.count}</span></li>
                <li><Upload size={15} /> <a target="_new" href="#/ui/firewall/source_nat">Import rules using the button in the grid footer</a></li>
                <li><Trash2 size={15} /> <a href="#" onClick={(e) => { e.preventDefault(); flush("/api/firewall/migration/flush_outbound", "/ui/firewall/source_nat"); }}>Remove all legacy outbound NAT rules</a> {busy ? <LoaderCircle size={14} className="spin" /> : null}</li>
              </>
            )}
          </ol>
        </section>
      ) : null}
      {ask ? <Ask {...ask} onClose={() => setAsk(null)} /> : null}
    </>
  );
}

export const pages = {
  "/firewall_nat_out.php": { feature: null, trail: ["Firewall", "NAT", "Outbound"], parts: [{ type: "fwNatOutbound" }] },
  "/ui/firewall/migration": { feature: null, trail: ["Firewall", "Migration assistant"], parts: [{ type: "fwMigration" }] },
};

export const parts = {
  fwNatOutbound: NatOutbound,
  fwMigration: FirewallMigration,
};
