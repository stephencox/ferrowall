// Firewall: Settings. 26.7 has no /ui/firewall/settings; its content is the
// legacy Advanced (system_advanced_firewall.php) and Normalization
// (firewall_scrub.php + firewall_scrub_edit.php) pages, shown here as tabs.
import { useEffect, useState, useTransition } from "react";
import { ArrowLeft, CopyPlus, Info, List, LoaderCircle, Pencil, Play, Plus, Trash2 } from "lucide-react";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { MultiSelect, Tabs, useApi } from "./kit.jsx";
import { leaveLegacy, useRouteParts } from "../../lib/router.js";
import "./schedule/schedule.css";

function Help({ children, open }) {
  return open ? <p className="field-help">{children}</p> : null;
}

export function Row({ label, help, children, allHelp }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="field">
      <div className="field-label">
        <label>{label}</label>
        {help ? (
          <button type="button" className={open || allHelp ? "icon help on" : "icon help"} aria-label={`Help for ${label}`} onClick={() => setOpen(!open)}>
            <Info size={14} />
          </button>
        ) : null}
      </div>
      <div className="field-control">
        {children}
        <Help open={open || allHelp}>{help}</Help>
      </div>
    </div>
  );
}

export function Check({ value, onChange, text }) {
  return (
    <label className="inline-switch">
      <Switch checked={Boolean(value)} label={text ?? "enabled"} onChange={onChange} /> {text}
    </label>
  );
}

// ---------- Advanced ----------

const OPTIMIZATION = [
  ["normal", "As the name says, it is the normal optimization algorithm"],
  ["high-latency", "Used for high latency links, such as satellite links. Expires idle connections later than default"],
  ["aggressive", "Expires idle connections quicker. More efficient use of CPU and memory but can drop legitimate idle connections"],
  ["conservative", "Tries to avoid dropping any legitimate idle connections at the expense of increased memory usage and CPU utilization."],
];

function Advanced({ anchor }) {
  const toast = useToast();
  const { data, reload } = useApi("/api/firewall/advanced/get");
  const [form, setForm] = useState(null);
  // system_advanced_firewall.php#<field> (the "#ref" of automatic rules): scroll to the field
  // and mark it, as the browser jumps to the anchor on the PHP page.
  const ready = form !== null;
  useEffect(() => {
    if (!ready || !anchor) return undefined;
    const target = document.querySelector(`.fw-settings [data-field="${CSS.escape(anchor)}"]`);
    const row = target?.closest(".field") ?? target;
    if (!row) return undefined;
    row.scrollIntoView({ block: "center" });
    row.classList.add("fw-anchor");
    const timer = setTimeout(() => row.classList.remove("fw-anchor"), 4000);
    return () => clearTimeout(timer);
  }, [ready, anchor]);
  // The stock page's ready handler starts with window_highlight_table_option(), which throws
  // when the fragment names no field ("#search=<rid>" from firewall_rule_lookup.php); the
  // handler stops there, so the syncookie toggle is never wired and "Statetable usage" stays
  // shown whatever syncookies is set to. A fragment naming a field, or none, works normally.
  const [scriptStopped, setScriptStopped] = useState(false);
  useEffect(() => {
    if (!ready || !anchor) return setScriptStopped(false);
    const named = Boolean(document.querySelector(`.fw-settings [data-field="${CSS.escape(anchor)}"]`)) || Object.hasOwn(form, anchor);
    return setScriptStopped(!named);
  }, [ready, anchor, form]);
  const [errors, setErrors] = useState([]);
  const [saved, setSaved] = useState("");
  const [allHelp, setAllHelp] = useState(false);
  const [pending, start] = useTransition();
  useEffect(() => {
    if (data?.advanced) setForm(data.advanced);
  }, [data]);
  if (!form) return <section className="panel"><div className="skeleton"><span /><span /><span /></div></section>;
  const set = (key) => (value) => setForm((current) => ({ ...current, [key]: value }));
  const text = (key, props = {}) => <input data-field={key} value={form[key] ?? ""} onChange={(e) => set(key)(e.target.value)} {...props} />;
  const check = (key, label) => <span data-field={key}><Check value={form[key]} onChange={set(key)} text={label} /></span>;
  const defaults = data?.defaults ?? {};

  function save(event) {
    event.preventDefault();
    start(async () => {
      const result = await postJson("/api/firewall/advanced/set", { advanced: form });
      if (result?.result === "saved") {
        setErrors([]);
        setSaved(result.message);
        reload();
      } else {
        setErrors(result?.errors ?? [failure(result, "Save failed.")]);
        setSaved("");
        toast("Save failed.", "bad");
      }
    });
  }

  const group = (title, rows) => (
    <section className="panel fw-settings-group">
      <h2>{title}</h2>
      {rows}
    </section>
  );

  return (
    <form onSubmit={save} className="fw-settings">
      {errors.length ? <div className="notice bad"><ul>{errors.map((e) => <li key={e}>{e}</li>)}</ul></div> : null}
      {saved ? <div className="notice"><p>{saved}</p></div> : null}
      <div className="fw-toolbar" style={{ justifyContent: "flex-end" }}>
        <Check value={allHelp} onChange={setAllHelp} text="full help" />
      </div>
      {group("Network Address Translation", (
        <>
          <Row label="Reflection for destination NAT" allHelp={allHelp} help="When enabled, this automatically creates additional NAT redirect rules for access to port forwards on your external IP addresses from within your internal networks. Individual rules may be configured to override this system setting on a per-rule basis.">{check("natreflection")}</Row>
          <Row label="Reflection for 1:1" allHelp={allHelp} help="Enables the automatic creation of additional NAT redirect rules for access to 1:1 mappings of your external IP addresses from within your internal networks. Individual rules may be configured to override this system setting on a per-rule basis.">{check("enablebinatreflection")}</Row>
          <Row label="Automatic outbound NAT for Reflection" allHelp={allHelp} help="Automatically create outbound NAT rules which assist inbound NAT rules that direct traffic back out to the same subnet it originated from.">{check("enablenatreflectionhelper")}</Row>
        </>
      ))}
      {group("Bogon Networks", (
        <Row label="Update Frequency" allHelp={allHelp} help="The frequency of updating the lists of IP addresses that are reserved (but not RFC 1918) or not yet assigned by IANA.">
          <select data-field="bogonsinterval" value={form.bogonsinterval || "monthly"} onChange={(e) => set("bogonsinterval")(e.target.value)}>
            <option value="monthly">Monthly</option>
            <option value="weekly">Weekly</option>
            <option value="daily">Daily</option>
          </select>
        </Row>
      ))}
      {group("Gateway Monitoring", (
        <Row label="Skip rules" allHelp={allHelp} help="By default, when a rule has a specific gateway set, and this gateway is down, rule is created and traffic is sent to default gateway. This option overrides that behavior and the rule is not created when gateway is down">{check("skip_rules_gw_down", "Skip rules when gateway is down")}</Row>
      ))}
      {group("Multi-WAN", (
        <>
          <Row label="Sticky connections" allHelp={allHelp} help="Successive connections will be redirected to the servers in a round-robin manner with connections from the same source being sent to the same gateway. This 'sticky connection' will exist as long as there are states that refer to this connection. Once the states expire, so will the sticky connection. Further connections from that host will be redirected to the next gateway in the round-robin. Set the source tracking timeout for sticky connections in seconds. By default this is 0, so source tracking is removed as soon as the state expires. Setting this timeout higher will cause the source/destination relationship to persist for longer periods of time.">
            {check("lb_use_sticky", "Use sticky connections")}
            {text("srctrack", { placeholder: "Source tracking timeout", title: "Source tracking timeout", style: { marginTop: 6 } })}
          </Row>
          <Row label="Shared forwarding" allHelp={allHelp} help="Using policy routing in the packet filter rules causes packets to skip processing for the traffic shaper and captive portal tasks. Using this option enables the sharing of such forwarding decisions between all components to accommodate complex setups.">{check("pf_share_forward", "Use shared forwarding between packet filter, traffic shaper and captive portal")}</Row>
          <Row label="Disable force gateway" allHelp={allHelp} help="Outgoing packets from this firewall on an interface which has a gateway will normally use the specified gateway for that interface. When this option is set the route will be selected by the system routing table instead.">{check("pf_disable_force_gw", "Disable automatic rules which force local services to use the assigned interface gateway.")}</Row>
        </>
      ))}
      {group("Schedules", (
        <Row label="Schedule States" allHelp={allHelp} help="By default schedules clear the states of existing connections when the expiration time has come. This option overrides that behavior by not clearing states for existing connections.">{check("schedule_states")}</Row>
      ))}
      {group("Logging", (
        <>
          <Row label="Default block" allHelp={allHelp} help="Packets that are blocked by the implicit default block rule will not be logged if you uncheck this option. Per-rule logging options are still respected.">{check("logdefaultblock", "Log packets matched from the default block rules")}</Row>
          <Row label="Default pass" allHelp={allHelp} help="Packets that are allowed by the implicit default pass rule will be logged if you check this option. Per-rule logging options are still respected.">{check("logdefaultpass", "Log packets matched from the default pass rules")}</Row>
          <Row label="Outbound NAT">{check("logoutboundnat", "Log packets matched by automatic outbound NAT rules")}</Row>
          <Row label="Bogon networks">{check("logbogons", "Log packets blocked by 'Block Bogon Networks' rules")}</Row>
          <Row label="Private networks">{check("logprivatenets", "Log packets blocked by 'Block Private Networks' rules")}</Row>
        </>
      ))}
      {group("Miscellaneous", (
        <>
          <Row label="Keep counters" allHelp={allHelp} help="Preserve rule counters across rule updates. Usually rule counters are reset to zero on every update of the ruleset. When this is set the system will try to match the counters to the still existing rules on filter reloads.">{check("keepcounters")}</Row>
          <Row label="Debug" allHelp={allHelp} help="Set the level of verbosity for various conditions">
            <select data-field="pfdebug" value={form.pfdebug} onChange={(e) => set("pfdebug")(e.target.value)}>
              <option value="none">Do not generate debug messages (none)</option>
              <option value="urgent">Generate debug messages only for serious errors (urgent)</option>
              <option value="misc">Generate debug messages for various errors (misc)</option>
              <option value="loud">Generate debug messages for common conditions (loud)</option>
            </select>
          </Row>
          <Row label="Firewall Optimization" allHelp={allHelp} help={<>Select the type of state table optimization to use{OPTIMIZATION.map(([k, v]) => <span key={k}><br /><strong>{k}</strong>: {v}</span>)}</>}>
            <select data-field="optimization" value={form.optimization} onChange={(e) => set("optimization")(e.target.value)}>
              {OPTIMIZATION.map(([k]) => <option key={k} value={k}>{k}</option>)}
            </select>
          </Row>
          <Row label="Bind states to interface" allHelp={allHelp} help="Set behaviour for keeping states, by default states are floating, but when this option is set they should match the interface. The default option (unchecked) matches states regardless of the interface, which is in most setups the best choice.">{check("state-policy")}</Row>
          <Row label="Disable Firewall" allHelp={allHelp} help="Warning: This will convert into a routing-only platform! Warning: This will also turn off NAT! If you only want to disable NAT, and not firewall rules, visit the Outbound NAT page.">{check("disablefilter", "Disable all packet filtering.")}</Row>
          <Row label="Firewall Adaptive Timeouts" allHelp={allHelp} help="Timeouts for states can be scaled adaptively as the number of state table entries grows. start: When the number of state entries exceeds this value, adaptive scaling begins. All timeout values are scaled linearly with factor (adaptive.end - number of states) / (adaptive.end - adaptive.start). end: When reaching this number of state entries, all timeout values become zero, effectively purging all state entries immediately. This value is used to define the scale factor, it should not actually be reached (set a lower state limit, see below). Note: Leave this blank for the default(0).">
            <div className="fw-inline"><span>start</span>{text("adaptivestart")}<span>end</span>{text("adaptiveend")}</div>
          </Row>
          <Row label="Firewall Maximum States" allHelp={allHelp} help={`Maximum number of connections to hold in the firewall state table. Note: Leave this blank for the default. On your system the default size is: ${defaults.maximumstates ?? ""}`}>{text("maximumstates")}</Row>
          <Row label="Firewall Maximum Fragments" allHelp={allHelp} help="Sets the maximum number of entries in the memory pool used for fragment reassembly. Note: Leave this blank for the default.">{text("maximumfrags")}</Row>
          <Row label="Firewall Maximum Table Entries" allHelp={allHelp} help={`Maximum number of table entries for systems such as aliases, sshlockout, bogons, etc, combined. Note: Leave this blank for the default.${form.maximumtableentries ? "" : ` On your system the default size is: ${defaults.maximumtableentries ?? ""}`}`}>{text("maximumtableentries")}</Row>
          <Row label="Static route filtering" allHelp={allHelp} help="This option only applies if you have defined one or more static routes. If it is enabled, traffic that enters and leaves through the same interface will not be checked by the firewall. This may be desirable in some situations where multiple subnets are connected to the same interface.">
            <span data-field="bypassstaticroutes"><Check value={form.bypassstaticroutes} onChange={(on) => set("bypassstaticroutes")(on ? "yes" : "")} text="Bypass firewall rules for traffic on the same interface" /></span>
          </Row>
          <Row label="Disable reply-to" allHelp={allHelp} help="With Multi-WAN you generally want to ensure traffic leaves the same interface it arrives on, hence reply-to is added automatically by default. When using bridging, you must disable this behavior if the WAN gateway IP is different from the gateway IP of the hosts behind the bridged interface.">
            <span data-field="disablereplyto"><Check value={form.disablereplyto} onChange={(on) => set("disablereplyto")(on ? "yes" : "")} text="Disable reply-to on WAN rules" /></span>
          </Row>
          <Row label="Disable anti-lockout" allHelp={allHelp} help={`When this is unchecked, access to the web GUI or SSH on the ${defaults.antilockout_interface ?? "LAN"} interface is always permitted, regardless of the user-defined firewall rule set. Check this box to disable the automatically added rule, so access is controlled only by the user-defined firewall rules. Ensure you have a firewall rule in place that allows you in, or you will lock yourself out.`}>{check("noantilockout", "Disable administration anti-lockout rule")}</Row>
          <Row label="Disable RFC4890 requirement rules" allHelp={allHelp} help="When selected, no automatic RFC4890 requirement rules will be created, blocking IPv6 without additional rules configured.">{check("no_ipv6_rfc4890_req")}</Row>
          <Row label="Disable port 0 block" allHelp={allHelp} help="When selected, no automatic rule blocking port 0 will be created.">{check("no_port0_block")}</Row>
          <Row label="Disable sshlockout" allHelp={allHelp} help="When selected, no automatic rule blocking failed login attempts will be created. You can still specify your own rule using the sshlockout table">{check("no_sshlockout")}</Row>
          <Row label="Disable rate limit rule" allHelp={allHelp} help="When selected, no automatic rule blocking rate limited sessions will be created. You can still specify your own rule using the virusprot table">{check("no_virusprot")}</Row>
          <Row label="Aliases Resolve Interval" allHelp={allHelp} help="Interval, in seconds, that will be used to resolve hostnames configured on aliases. Note: Leave this blank for the default (300s).">{text("aliasesresolveinterval")}</Row>
          <Row label="Check certificate of aliases URLs" allHelp={allHelp} help="Make sure the certificate is valid for all HTTPS addresses on aliases. If it's not valid or is revoked, do not download it.">{check("checkaliasesurlcert", "Verify HTTPS certificates when downloading alias URLs")}</Row>
        </>
      ))}
      {group("Anti DDOS", (
        <Row label="Enable syncookies" allHelp={allHelp} help="When syncookies are active, the firewall will answer each incoming TCP SYN with a syncookie SYN ACK for all state tracked connections without allocating any resources. TCP connections bound to stateless rules will be silently dropped for implementational reasons.">
          <select data-field="syncookies" value={form.syncookies ?? ""} onChange={(e) => set("syncookies")(e.target.value)}>
            <option value="">never (default)</option>
            <option value="always">always</option>
            <option value="adaptive">adaptive</option>
          </select>
          {form.syncookies === "adaptive" || scriptStopped ? (
            <div className="fw-inline" style={{ marginTop: 6 }}>
              <span>Statetable usage — Start (%)</span>{text("syncookies_adaptstart")}<span>End (%)</span>{text("syncookies_adaptend")}
            </div>
          ) : null}
        </Row>
      ))}
      <section className="panel fw-section">
        <button type="submit" className="btn primary" disabled={pending}>{pending ? <LoaderCircle size={15} className="spin" /> : null} Save</button>
      </section>
    </form>
  );
}

// ---------- Normalization ----------

function NetCell({ not, net }) {
  if (!net) return null;
  return (
    <>
      {not ? "!" : ""}
      {net.alias ? (
        <span className="fw-alias" title={net.description}>{net.value} <List size={13} /></span>
      ) : net.label}
    </>
  );
}

function ScrubEdit({ target, onClose, onSaved }) {
  const [data, setData] = useState(null);
  const [form, setForm] = useState(null);
  const [errors, setErrors] = useState([]);
  const [showSrcPort, setShowSrcPort] = useState(false);
  const [pending, start] = useTransition();
  useEffect(() => {
    const url = target.id !== undefined ? `/api/firewall/scrub/get_rule/${target.id}` : target.dup !== undefined ? `/api/firewall/scrub/get_rule?dup=${target.dup}` : "/api/firewall/scrub/get_rule";
    getJson(url).then((result) => {
      setData(result);
      setForm(Object.fromEntries(Object.entries(result?.rule ?? {}).map(([k, v]) => [k, v ?? ""])));
    });
  }, [target]);
  if (!form) return <Modal title="Edit Firewall scrub rule" onClose={onClose}><div className="skeleton"><span /><span /></div></Modal>;
  const opts = data.options;
  const set = (key) => (value) => setForm((current) => ({ ...current, [key]: value }));
  const special = (value) => value === "any" || opts.network_aliases.includes(value);
  const masks = Array.from({ length: 128 }, (_, i) => 128 - i);

  const netControl = (key, maskKey, label) => (
    <div className="fw-inline">
      <select aria-label={label} value={special(form[key]) ? form[key] : "__single"} onChange={(e) => set(key)(e.target.value === "__single" ? "" : e.target.value)}>
        <option value="__single">Single host or Network</option>
        <optgroup label="Aliases">{opts.network_aliases.map((a) => <option key={a} value={a}>{a}</option>)}</optgroup>
        <optgroup label="Networks">{opts.networks.map(([k, v]) => <option key={k} value={k}>{v}</option>)}</optgroup>
      </select>
      {!special(form[key]) ? (
        <>
          <input aria-label={`${label} address`} value={form[key]} onChange={(e) => set(key)(e.target.value)} />
          /
          <select aria-label={`${label} mask`} value={form[maskKey]} onChange={(e) => set(maskKey)(e.target.value)}>
            <option value="" />
            {masks.map((m) => <option key={m} value={m}>{m}</option>)}
          </select>
        </>
      ) : null}
    </div>
  );
  const portControl = (key, label) => {
    const known = form[key] === "" || opts.port_aliases.includes(form[key]) || opts.wellknown.some(([k]) => k === form[key]);
    return (
      <div className="fw-inline">
        <select aria-label={label} value={known ? form[key] : "__other"} onChange={(e) => set(key)(e.target.value === "__other" ? form[key] || " " : e.target.value)}>
          <option value="__other">(other)</option>
          <optgroup label="Aliases">{opts.port_aliases.map((a) => <option key={a} value={a}>{a}</option>)}</optgroup>
          <optgroup label="Well-known ports">
            <option value="">any</option>
            {opts.wellknown.map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </optgroup>
        </select>
        {!known ? <input aria-label={`${label} value`} value={form[key].trim()} onChange={(e) => set(key)(e.target.value)} /> : null}
      </div>
    );
  };

  function save(event) {
    event.preventDefault();
    start(async () => {
      const body = { rule: form, after: data.after };
      const result = await postJson(data.id !== null ? `/api/firewall/scrub/set_rule/${data.id}` : "/api/firewall/scrub/add_rule", body);
      if (result?.result === "saved") onSaved();
      else setErrors(result?.errors ?? [failure(result, "Save failed.")]);
    });
  }

  const revision = (entry) => (entry ? `${new Date(Number(entry.time) * 1000).toLocaleString()} (${entry.username})` : "");
  return (
    <Modal
      title="Edit Firewall scrub rule"
      wide
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="submit" form="fw-scrub-edit" className="btn primary" disabled={pending}>Save</button>
        </>
      }
    >
      <form id="fw-scrub-edit" className="dialog-form" onSubmit={save}>
        {errors.length ? <div className="notice bad"><ul>{errors.map((e) => <li key={e}>{e}</li>)}</ul></div> : null}
        <Row label="Disabled" help="Set this option to disable this rule without removing it from the list."><Check value={form.disabled} onChange={(on) => set("disabled")(on ? "yes" : "")} text="Disable this rule" /></Row>
        <Row label="Interface" help="Choose on which interface packets must come in to match this rule.">
          <MultiSelect id="fw-scrub-if" value={Array.isArray(form.interface) ? form.interface.join(",") : form.interface} options={opts.interfaces.map(([key, label]) => ({ key, label }))} onChange={set("interface")} placeholder="Select interfaces..." />
        </Row>
        <Row label="Direction">
          <select value={form.direction} onChange={(e) => set("direction")(e.target.value)}>
            <option value="">Any</option>
            <option value="in">In</option>
            <option value="out">Out</option>
          </select>
        </Row>
        <Row label="Protocol" help="Choose which IP protocol this rule should match.">
          <select value={form.proto} onChange={(e) => set("proto")(e.target.value)}>
            {opts.protocols.map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
        </Row>
        <Row label="Source / Invert" help="Use this option to invert the sense of the match."><Check value={form.srcnot} onChange={(on) => set("srcnot")(on ? "yes" : "")} /></Row>
        <Row label="Source">{netControl("src", "srcmask", "Source")}</Row>
        <Row label="Source port" help="Specify the port or port range for the destination of the packet for this mapping. To specify a range, use from:to (example 81:85).">
          {/* #show_srcport_adv: hidden behind "Advanced" until opened or set. */}
          {showSrcPort || form.srcport ? portControl("srcport", "Source port") : (
            <button type="button" className="btn" onClick={() => setShowSrcPort(true)}>Advanced</button>
          )}
        </Row>
        <Row label="Destination / Invert" help="Use this option to invert the sense of the match."><Check value={form.dstnot} onChange={(on) => set("dstnot")(on ? "yes" : "")} /></Row>
        <Row label="Destination">{netControl("dst", "dstmask", "Destination")}</Row>
        <Row label="Destination port" help="Specify the port or port range for the destination of the packet for this mapping. To specify a range, use from:to (example 81:85).">{portControl("dstport", "Destination port")}</Row>
        <Row label="Description" help="You may enter a description here for your reference (not parsed)."><input value={form.descr} onChange={(e) => set("descr")(e.target.value)} /></Row>
        <h3 className="dialog-header">Normalizations</h3>
        <Row label="No scrub (NOT)" help="Enabling this option will disable scrub (normalization) for traffic matching this rule."><Check value={form.noscrub === "1" || form.noscrub === true} onChange={(on) => set("noscrub")(on ? "1" : "")} /></Row>
        <Row label="Max mss" help="Enforces a maximum MSS for matching TCP packets."><input value={form["max-mss"]} onChange={(e) => set("max-mss")(e.target.value)} /></Row>
        <Row label="TOS / DSCP">
          <select value={form["set-tos"]} onChange={(e) => set("set-tos")(e.target.value)}>
            {opts.tos.map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
        </Row>
        <Row label="Minimum TTL" help="Enforces a minimum TTL for matching IP packets."><input value={form["min-ttl"]} onChange={(e) => set("min-ttl")(e.target.value)} /></Row>
        <Row label="Do not fragment" help="Clears the dont-fragment bit from a matching IP packet."><Check value={form["no-df"]} onChange={(on) => set("no-df")(on ? "1" : "")} /></Row>
        <Row label="Random ID" help="Replaces the IP identification field with random values to compensate for operating systems that use predictable values. This option only applies to packets that are not fragmented after the optional packet reassembly."><Check value={form["random-id"]} onChange={(on) => set("random-id")(on ? "1" : "")} /></Row>
        {data.created || data.updated ? (
          <>
            <h3 className="dialog-header">Rule Information</h3>
            <Row label="Created"><p className="field-static">{revision(data.created)}</p></Row>
            <Row label="Updated"><p className="field-static">{revision(data.updated)}</p></Row>
          </>
        ) : null}
      </form>
    </Modal>
  );
}

function Normalization() {
  const toast = useToast();
  const { data, reload } = useApi("/api/firewall/scrub/get");
  const [general, setGeneral] = useState(null);
  const [allHelp, setAllHelp] = useState(false);
  const [picked, setPicked] = useState(() => new Set());
  const [editing, setEditing] = useState(null);
  // firewall_scrub_edit.php[?dup=N|id=N]: the edit page, here as the dialog (dup wins, as in PHP).
  const linked = useRouteParts();
  useEffect(() => {
    if (linked.path !== "/firewall_scrub_edit.php") return;
    const dup = linked.query.get("dup");
    const id = linked.query.get("id");
    setEditing(dup !== null ? { dup } : id !== null ? { id } : {});
  }, [linked]);
  const closeEditor = () => {
    setEditing(null);
    leaveLegacy("/firewall_scrub_edit.php", "/firewall_scrub.php");
  };
  const [confirm, setConfirm] = useState(null);
  const [applied, setApplied] = useState("");
  const [pending, start] = useTransition();
  useEffect(() => {
    if (data?.general) setGeneral(data.general);
  }, [data]);
  if (!data || !general) return <section className="panel"><div className="skeleton"><span /><span /></div></section>;
  const call = (url, body) =>
    start(async () => {
      const result = await postJson(url, body ?? {});
      if (result?.result === "failed") toast(failure(result, "The change was refused."), "bad");
      setPicked(new Set());
      reload();
    });
  const rules = data.rules ?? [];
  return (
    <>
      {applied ? <div className="notice"><p>{applied}</p></div> : null}
      {data.dirty ? (
        <div className="apply-banner" role="alert">
          <span>The firewall rule configuration has been changed. You must apply the changes in order for them to take effect.</span>
          <button
            type="button"
            className="btn primary"
            disabled={pending}
            onClick={() => start(async () => {
              const result = await postJson("/api/firewall/scrub/apply", {});
              setApplied(result?.message ?? "");
              reload();
            })}
          >
            Apply changes
          </button>
        </div>
      ) : null}
      <form className="panel fw-settings-group" onSubmit={(e) => { e.preventDefault(); call("/api/firewall/scrub/set_general", { general }); }}>
        <div className="fw-toolbar" style={{ justifyContent: "space-between" }}>
          <h2>General settings</h2>
          {/* firewall_scrub.php's "full help" toggle (show_all_help_page). */}
          <Check value={allHelp} onChange={setAllHelp} text="full help" />
        </div>
        <Row label="Disable interface scrub" allHelp={allHelp} help="Disable all default interface scrubbing rules, mss clamping will also be disabled when you check this. Detailed settings specified below will still be used.">
          <Check value={general.scrub_interface_disable} onChange={(on) => setGeneral({ ...general, scrub_interface_disable: on })} />
        </Row>
        {!general.scrub_interface_disable ? (
          <>
            <Row label="IP Do-Not-Fragment" allHelp={allHelp} help="This allows for communications with hosts that generate fragmented packets with the don't fragment (DF) bit set. Linux NFS is known to do this. This will cause the filter to not drop such packets but instead clear the don't fragment bit.">
              <Check value={general.scrubnodf} onChange={(on) => setGeneral({ ...general, scrubnodf: on })} />
            </Row>
            <Row label="IP Random id" allHelp={allHelp} help="Replaces the IP identification field of packets with random values to compensate for operating systems that use predictable values. This option only applies to packets that are not fragmented after the optional packet reassembly.">
              <Check value={general.scrubrnid} onChange={(on) => setGeneral({ ...general, scrubrnid: on })} />
            </Row>
          </>
        ) : null}
        <div className="fw-section"><button type="submit" className="btn primary">Save</button></div>
      </form>
      <section className="panel grid">
        <header className="panel-head"><h2>Detailed settings</h2></header>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th className="pick"><input type="checkbox" aria-label="Select all" checked={rules.length > 0 && picked.size === rules.length} onChange={() => setPicked(picked.size === rules.length ? new Set() : new Set(rules.map((r) => r.id)))} /></th>
                <th />
                <th>Interfaces</th>
                <th>Source</th>
                <th>Destination</th>
                <th>Description</th>
                <th className="actions">
                  <button type="button" className="icon" title="Add" aria-label="Add" onClick={() => setEditing({})}><Plus size={15} /></button>
                  <button type="button" className="icon" title="Move selected rules to end" aria-label="Move selected rules to end" disabled={!picked.size} onClick={() => call(`/api/firewall/scrub/move_rule/${rules.length}`, { rules: [...picked] })}><ArrowLeft size={15} /></button>
                  <button type="button" className="icon danger" title="delete selected rules" aria-label="delete selected rules" disabled={!picked.size} onClick={() => setConfirm([...picked])}><Trash2 size={15} /></button>
                </th>
              </tr>
            </thead>
            <tbody>
              {rules.map((rule) => (
                <tr key={rule.id} className={rule.disabled ? "off" : ""}>
                  <td className="pick"><input type="checkbox" aria-label="Select rule" checked={picked.has(rule.id)} onChange={() => setPicked((current) => { const next = new Set(current); next.has(rule.id) ? next.delete(rule.id) : next.add(rule.id); return next; })} /></td>
                  <td>
                    <button type="button" className="icon" title={rule.disabled ? "Enable" : "Disable"} aria-label={rule.disabled ? "Enable" : "Disable"} onClick={() => call(`/api/firewall/scrub/toggle_rule/${rule.id}`)}>
                      <Play size={15} className={rule.disabled ? "faint" : "yes"} />
                    </button>
                  </td>
                  <td>{rule.interfaces}</td>
                  <td><NetCell not={rule.srcnot} net={rule.src} /></td>
                  <td><NetCell not={rule.dstnot} net={rule.dst} /></td>
                  <td>{rule.descr}</td>
                  <td className="actions">
                    <button type="button" className="icon" title="Move selected rules before this rule" aria-label="Move selected rules before this rule" disabled={!picked.size} onClick={() => call(`/api/firewall/scrub/move_rule/${rule.id}`, { rules: [...picked] })}><ArrowLeft size={15} /></button>
                    <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => setEditing({ id: rule.id })}><Pencil size={15} /></button>
                    <button type="button" className="icon danger" title="Delete" aria-label="Delete" onClick={() => setConfirm([rule.id])}><Trash2 size={15} /></button>
                    <button type="button" className="icon" title="Clone" aria-label="Clone" onClick={() => setEditing({ dup: rule.id })}><CopyPlus size={15} /></button>
                  </td>
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr><td colSpan={7} className="faint small"><List size={13} /> Alias (click to view/edit)</td></tr>
            </tfoot>
          </table>
        </div>
      </section>
      {editing ? <ScrubEdit key={JSON.stringify(editing)} target={editing} onClose={closeEditor} onSaved={() => { closeEditor(); reload(); }} /> : null}
      {confirm ? (
        <Modal
          title="Rules"
          onClose={() => setConfirm(null)}
          footer={
            <>
              <div className="grow" />
              <button type="button" className="btn" onClick={() => setConfirm(null)}>No</button>
              <button type="button" className="btn danger" onClick={() => { call(`/api/firewall/scrub/del_rule/${confirm.join(",")}`); setConfirm(null); }}>Yes</button>
            </>
          }
        >
          <p>{confirm.length === 1 ? "Do you really want to delete this rule?" : "Do you really want to delete the selected rules?"}</p>
        </Modal>
      ) : null}
    </>
  );
}

const NORMALIZATION_PATHS = ["/firewall_scrub.php", "/firewall_scrub_edit.php"];

export function FirewallSettings() {
  // The legacy URL picks the tab: system_advanced_firewall.php is Advanced, firewall_scrub*.php
  // is Normalization; /ui/firewall/settings#normalization also works.
  const linked = useRouteParts();
  const fromUrl = NORMALIZATION_PATHS.includes(linked.path) || linked.fragment === "normalization" ? "normalization" : "advanced";
  const [tab, setTab] = useState(fromUrl);
  useEffect(() => setTab(fromUrl), [fromUrl, linked.route]);
  const anchor = linked.path === "/system_advanced_firewall.php" ? linked.fragment.split(/[?&]/)[0] : "";
  return (
    <>
      <Tabs tabs={[{ id: "advanced", label: "Advanced" }, { id: "normalization", label: "Normalization" }]} active={tab} onChange={setTab} />
      {tab === "advanced" ? <Advanced anchor={anchor} /> : <Normalization />}
    </>
  );
}

/** The 26.7 menu pages themselves (no tab bar, as the stock pages have none). */
function AdvancedPage() {
  const linked = useRouteParts();
  return <Advanced anchor={linked.fragment.split(/[?&]/)[0]} />;
}

export const pages = {
  "/ui/firewall/settings": { feature: null, parts: [{ type: "fwSettings" }] },
  "/system_advanced_firewall.php": { feature: null, parts: [{ type: "fwAdvancedPage" }] },
  "/firewall_scrub.php": { feature: null, parts: [{ type: "fwScrubPage" }] },
  "/firewall_scrub_edit.php": { feature: null, parts: [{ type: "fwScrubPage" }], trail: ["Firewall", "Settings", "Normalization"] },
};

export const parts = {
  fwSettings: FirewallSettings,
  fwAdvancedPage: AdvancedPage,
  fwScrubPage: Normalization,
};
