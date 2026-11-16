// Interfaces: [LAN] / [WAN] / [OPTn]: interfaces.php?if=<name>.
// Sections, fields, help and show/hide rules follow the 26.7 page; Save
// posts the form like the page does (checkboxes only when checked, every
// other input always) to /api/interfaces/legacy_interface/set/<if>, and the
// "Apply changes" banner calls .../apply/<if> (see ifpage.rs).
// A wireless interface adds the page's two wireless tables (ifwireless.jsx).
import { useEffect, useState, useTransition } from "react";
import { CircleHelp, LoaderCircle } from "lucide-react";
import { Skeleton, Switch, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { go } from "../../lib/router.js";
import { WIRELESS_CHECKBOXES, WirelessSections, wirelessForm, wirelessPost } from "./ifwireless.jsx";

/** Checkbox inputs: posted (with their value) only when checked. */
const CHECKBOXES = {
  enable: "yes", lock: "yes", blockpriv: "yes", blockbogons: "yes", promisc: "yes", gateway_interface: "yes",
  hw_settings_overwrite: "yes", disablechecksumoffloading: "yes", disablesegmentationoffloading: "yes", disablelargereceiveoffloading: "yes",
  dhcpoverridemtu: "yes", dhcp6prefixonly: "yes", dhcp6_request_dns: "yes", "dhcp6-ia-pd-send-hint": "yes", dhcp6_rapid_commit: "yes",
  adv_dhcp6_interface_statement_information_only_enable: "on", adv_dhcp6_id_assoc_statement_address_enable: "on",
  adv_dhcp6_id_assoc_statement_prefix_enable: "on", dhcpd6track6allowoverride: "yes",
  ...WIRELESS_CHECKBOXES,
};

const PD_LEN = [...Array.from({ length: 17 }, (_, bits) => [String(bits), String(64 - bits)]), ["none", "None"]];
const PT_FIELDS = ["adv_dhcp_pt_timeout", "adv_dhcp_pt_retry", "adv_dhcp_pt_select_timeout", "adv_dhcp_pt_reboot", "adv_dhcp_pt_backoff_cutoff", "adv_dhcp_pt_initial_interval"];
const PT_PRESETS = { DHCP: ["60", "300", "0", "10", "120", "10"], OPNsense: ["60", "15", "0", "", "", "1"], Clear: ["", "", "", "", "", ""] };

/** `$pconfig` from the API as the form's initial input values. */
function toForm(config, data) {
  const form = {};
  for (const [key, value] of Object.entries(config ?? {})) {
    if (key in CHECKBOXES) form[key] = value === true || (typeof value === "string" && value !== "" && value !== "0");
    else form[key] = value === null || value === undefined || value === false ? "" : String(value);
  }
  const first = (list, fallback = "") => (list?.length ? list[0][0] : fallback);
  // Selects without a matching option post their first option, as in the browser.
  if (!form.subnet) form.subnet = "32";
  if (!form.subnetv6) form.subnetv6 = "128";
  if (!form["alias-subnet"]) form["alias-subnet"] = "32";
  if (!form.gateway || !(data.gateways4 ?? []).some((gw) => gw.name === form.gateway)) form.gateway = "none";
  if (!form.gatewayv6 || !(data.gateways6 ?? []).some((gw) => gw.name === form.gatewayv6)) form.gatewayv6 = "none";
  if (!PD_LEN.some(([value]) => value === form["dhcp6-ia-pd-len"])) form["dhcp6-ia-pd-len"] = "0";
  if (!form["prefix-6rd-v4plen"]) form["prefix-6rd-v4plen"] = "0";
  if (!["0", "1", "2"].includes(form.disablevlanhwfilter)) form.disablevlanhwfilter = "0";
  for (const kind of ["track6", "idassoc6"]) {
    const parents = data.track6_interfaces ?? [];
    if (!parents.some((item) => item.key === form[`${kind}-interface`])) form[`${kind}-interface`] = parents[0]?.key ?? "";
    if (!form[`${kind}-prefix-id--hex`]) form[`${kind}-prefix-id--hex`] = "0";
  }
  form.type = form.type || first(data.types4, "none");
  form.type6 = form.type6 || first(data.types6, "none");
  form.mediaopt = config?.media ? `${config.media} ${config.mediaopt ?? ""}`.trim() : "";
  form.adv_dhcp_pt_values = "SavedCfg";
  return data.wireless_form ? wirelessForm(form, data.wireless_form) : form;
}

/** The POST body: every input except unchecked boxes and options the page does not render. */
function toPost(form, data, ifname) {
  const body = { if: ifname };
  for (const [key, value] of Object.entries(form)) {
    if (key in CHECKBOXES) {
      if (value) body[key] = CHECKBOXES[key];
      continue;
    }
    if (key === "mediaopt" && (data.mediaopts ?? []).length <= 1) continue;
    if (key === "disablevlanhwfilter" && !data.hwif) continue;
    if ((key === "track6-interface" || key === "idassoc6-interface") && !(data.track6_interfaces ?? []).length) continue;
    if (["adv_dhcp_config_advanced", "adv_dhcp_config_file_override", "adv_dhcp6_config_advanced", "adv_dhcp6_config_file_override"].includes(key) && !value) continue;
    body[key] = value;
  }
  return data.wireless_form ? wirelessPost(body, data.wireless_form) : body;
}

function Row({ label, help, fullHelp, children, hidden }) {
  if (hidden) return null;
  return (
    <div className="field">
      <div className="field-label"><label>{label}</label></div>
      <div className="field-control">
        {children}
        {help && fullHelp ? <p className="field-help">{help}</p> : null}
      </div>
    </div>
  );
}

function Section({ title, children }) {
  return (
    <fieldset className="ifc-section">
      <legend>{title}</legend>
      {children}
    </fieldset>
  );
}

export function InterfacePage({ ifname }) {
  const toast = useToast();
  const [data, setData] = useState(null);
  const [form, setForm] = useState(null);
  const [errors, setErrors] = useState([]);
  const [fullHelp, setFullHelp] = useState(false);
  const [pending, start] = useTransition();
  const [applying, startApply] = useTransition();
  const load = () =>
    getJson(`/api/interfaces/legacy_interface/get/${ifname}`).then((result) => {
      setData(result);
      if (result?.interface) setForm(toForm(result.interface, result));
    });
  useEffect(() => {
    setForm(null);
    setErrors([]);
    load();
  }, [ifname]);
  // interfaces.php GET without a configured ?if= redirects to the assignments.
  useEffect(() => {
    if (data?.input_errors?.includes("Unknown interface.")) go("/ui/interfaces/assignment");
  }, [data]);
  if (data?.input_errors) return <div className="notice bad"><p>{data.input_errors.join(" ")}</p></div>;
  if (!form) return <section className="panel"><Skeleton rows={8} /></section>;

  const set = (key, value) => setForm((current) => ({ ...current, [key]: value }));
  const text = (key, props = {}) => <input value={form[key] ?? ""} onChange={(event) => set(key, event.target.value)} {...props} />;
  const check = (key, label) => (
    <label className="inline-switch"><Switch checked={Boolean(form[key])} label={label} onChange={(value) => set(key, value)} /> {label}</label>
  );
  const select = (key, options) => (
    <select value={form[key] ?? ""} onChange={(event) => set(key, event.target.value)}>
      {/* An optionless selectpicker reads "Nothing selected"; it adds no value to the form. */}
      {options.length ? null : <option value="" disabled>Nothing selected</option>}
      {options.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
    </select>
  );
  const bits = (from, to) => Array.from({ length: from - to + 1 }, (_, index) => String(from - index)).map((value) => [value, value]);
  const help = { fullHelp };
  const type = form.type;
  const type6 = form.type6;
  const dhcpMode = form.adv_dhcp_config_file_override ? "file" : form.adv_dhcp_config_advanced ? "advanced" : "basic";
  const dhcp6Mode = form.adv_dhcp6_config_file_override ? "file" : form.adv_dhcp6_config_advanced ? "advanced" : "basic";
  const setMode = (prefix, mode) =>
    setForm((current) => ({ ...current, [`${prefix}_config_advanced`]: mode === "advanced" ? "advanced" : "", [`${prefix}_config_file_override`]: mode === "file" ? "file" : "" }));
  const priorities = [["", "Disabled"], ...(data.vlan_priorities ?? [])];
  const parents = (data.track6_interfaces ?? []).map((item) => [item.key, item.descr]);
  const parentId = (kind) => (data.track6_interfaces ?? []).find((item) => item.key === form[`${kind}-interface`])?.dhcpv6_id ?? "";
  const mtuCalc = !Number.isNaN(Number(form.mtu)) && Number(form.mtu) > 8 ? Number(form.mtu) - 8 : 1492;

  const save = () =>
    start(async () => {
      const response = await postJson(`/api/interfaces/legacy_interface/set/${ifname}`, { interface: toPost(form, data, ifname) });
      if (response?.result === "saved") {
        setErrors([]);
        await load();
      } else {
        setErrors(response?.input_errors ?? [failure(response)]);
      }
    });
  const apply = () =>
    startApply(async () => {
      const response = await postJson(`/api/interfaces/legacy_interface/apply/${ifname}`, { apply: "Apply changes", if: ifname });
      if (response?.result !== "ok") toast(failure(response), "bad");
      await load();
    });

  const track = (kind) => (
    <>
      <Row label="Parent interface" help="This selects the dynamic IPv6 WAN interface to track for configuration" {...help}>{select(`${kind}-interface`, parents)}</Row>
      <Row label="Assign prefix ID" help="The value in this field is the delegated hexadecimal IPv6 prefix ID. This determines the configurable /64 network ID based on the dynamic IPv6 connection." {...help}>
        {text(`${kind}-prefix-id--hex`)}
      </Row>
      <Row label="Reserved prefix range" help="The value in this field is the length of the reserved prefix range for downstream prefix delegation. The range starts at the given prefix ID. The default is to only reserve the given prefix ID." {...help}>
        {text(`${kind}_prefix_range`, { placeholder: "1" })}
      </Row>
      <Row label="Optional interface ID" help="The value in this field is the numeric IPv6 interface ID used to construct the lower part of the resulting IPv6 prefix address. Setting a hex value will use that fixed value in its lower address part." {...help}>
        {text(`${kind}_ifid--hex`)}
      </Row>
      <Row label="Optional prefix IAID" help="The ID to use for prefix request identity association if required to be non-standard." {...help}>
        {text(`${kind}_assoc_pd`, { placeholder: parentId(kind) })}
      </Row>
      {kind === "track6" ? (
        <Row label="Manual configuration" help="If this option is set, you will be able to manually set the DHCPv6 and Router Advertisements service for this interface. Use with care." {...help}>
          {check("dhcpd6track6allowoverride", "Allow manual adjustment of DHCPv6 and Router Advertisements")}
        </Row>
      ) : null}
    </>
  );

  return (
    <>
      {errors.length ? (
        <div className="notice bad" role="alert">
          <p>The following input errors were detected:</p>
          <ul>{errors.map((error, index) => <li key={index}>{error}</li>)}</ul>
        </div>
      ) : null}
      {data.dirty ? (
        <div className="ifc-apply dirty" role="status">
          <span>
            {`The ${form.descr || data.descr} configuration has been changed.`}<br />
            You must apply the changes in order for them to take effect.<br />
            {"Don't forget to adjust the DHCP Server range if needed after applying."}
          </span>
          <button type="button" className="btn primary" disabled={applying} onClick={apply}>
            {applying ? <LoaderCircle size={15} className="spin" /> : null} Apply changes
          </button>
        </div>
      ) : null}
      <section className="panel settings ifc-ifpage">
        <header className="panel-head">
          <h2>Basic configuration</h2>
          <div className="grow" />
          <label className="inline-switch">
            <Switch checked={fullHelp} onChange={setFullHelp} label="full help" />
            <CircleHelp size={14} /> full help
          </label>
        </header>
        <Section title="Basic configuration">
          <Row label="Enable">{check("enable", "Enable Interface")}</Row>
          <Row label="Lock">{check("lock", "Prevent interface removal")}</Row>
          <Row label="Identifier" help="The internal configuration identifier of this interface." {...help}><p className="field-static mono">{data.identifier}</p></Row>
          <Row label="Device" help="The assigned network device name of this interface." {...help}><p className="field-static mono">{data.device}</p></Row>
          <Row label="Description" help="Enter a description (name) for the interface here." {...help}>{text("descr")}</Row>
        </Section>
        {form.enable ? (
          <>
            <Section title="Generic configuration">
              <Row label="Block private networks" help="When set, this option blocks traffic from IP addresses that are reserved for private networks as per RFC 1918 as well as loopback, link-local and Carrier-grade NAT addresses. This option should only be set for WAN interfaces that use the public IP address space." {...help}>
                {check("blockpriv", "Block private networks")}
              </Row>
              <Row label="Block bogon networks" help="When set, this option blocks traffic from IP addresses that are reserved (but not RFC 1918) or not yet assigned by IANA. Bogons are prefixes that should never appear in the Internet routing table, and obviously should not appear as the source address in any packets you receive." {...help}>
                {check("blockbogons", "Block bogon networks")}
              </Row>
              <Row label="IPv4 Configuration Type">{select("type", data.types4 ?? [])}</Row>
              <Row label="IPv6 Configuration Type">{select("type6", data.types6 ?? [])}</Row>
              <Row label="MAC address" help={'This field can be used to spoof the MAC address of the interface. Enter a MAC address in the following format: xx:xx:xx:xx:xx:xx or leave blank if unsure. This may only be required e.g. with certain cable connections on a WAN interface. When used on a single VLAN interface the setting "Promiscuous mode" is required for this to work. Alternatively, the parent interface MAC can be spoofed applying the MAC address to all attached VLAN children automatically.'} {...help}>
                {text("spoofmac")}
              </Row>
              <Row label="Promiscuous mode" help="Put interface into permanently promiscuous mode. Only to be used for specific usecases requiring the interface to receive all packets being received. When unsure, leave this disabled." {...help}>
                {check("promisc", "Promiscuous mode")}
              </Row>
              <Row label="MTU" help="If you leave this field blank, the adapter's default MTU will be used. This is typically 1500 bytes but can vary in some circumstances." {...help}>
                {text("mtu")}
                {type === "pppoe" || type === "pptp" ? <small className="faint">{`Calculated PPP MTU: ${mtuCalc}`}</small> : null}
              </Row>
              <Row label="MSS" help="If you enter a value in this field, then MSS clamping for TCP connections to the value entered above minus 40 (IPv4) or 60 (IPv6) will be in effect (TCP/IP header size)." {...help}>{text("mss")}</Row>
              <Row label="Speed and duplex" hidden={(data.mediaopts ?? []).length <= 1} help="Here you can explicitly set speed and duplex mode for this interface. WARNING: You MUST leave this set to autoselect (automatically negotiate speed) unless the port this interface connects to has its speed and duplex forced." {...help}>
                {select("mediaopt", [["", "Default (no preference, typically autoselect)"], ...(data.mediaopts ?? []).map((item) => [item, item])])}
              </Row>
              <Row label="Dynamic gateway policy" help="If the destination is directly reachable via an interface requiring no intermediary system to act as a gateway, you can select this option which allows dynamic gateways to be created without direct target addresses. Some tunnel types support this." {...help}>
                {check("gateway_interface", "This interface does not require an intermediate system to act as a gateway")}
              </Row>
            </Section>
            {data.hwif ? (
              <Section title="Hardware settings">
                <Row label="Overwrite global settings">{check("hw_settings_overwrite", "Overwrite custom interface hardware settings with settings specified below")}</Row>
                {form.hw_settings_overwrite ? (
                  <>
                    <Row label="Hardware CRC" help="Checking this option will disable hardware checksum offloading. Checksum offloading is broken in some hardware, particularly some Realtek cards." {...help}>{check("disablechecksumoffloading", "Disable hardware checksum offload")}</Row>
                    <Row label="Hardware TSO" help="Checking this option will disable hardware TCP segmentation offloading (TSO, TSO4, TSO6). This offloading is broken in some hardware drivers, and may impact performance with some specific NICs." {...help}>{check("disablesegmentationoffloading", "Disable hardware TCP segmentation offload")}</Row>
                    <Row label="Hardware LRO" help="Checking this option will disable hardware large receive offloading (LRO). This offloading is broken in some hardware drivers, and may impact performance with some specific NICs." {...help}>{check("disablelargereceiveoffloading", "Disable hardware large receive offload")}</Row>
                    <Row label="VLAN Hardware Filtering" help="Set usage of VLAN hardware filtering. This hardware acceleration may be broken in a particular device driver, or may impact performance." {...help}>
                      {select("disablevlanhwfilter", [["0", "Enable VLAN Hardware Filtering"], ["1", "Disable VLAN Hardware Filtering"], ["2", "Leave default"]])}
                    </Row>
                  </>
                ) : null}
              </Section>
            ) : null}
            {type === "staticv4" ? (
              <Section title="Static IPv4 configuration">
                <Row label="IPv4 address"><div className="with-button">{text("ipaddr")}{select("subnet", bits(32, 1))}</div></Row>
                <Row label="IPv4 gateway rules" help="Select a gateway from the list to reply the incoming packets to the proper next hop on their way back and apply source NAT when configured. This is typically disabled for LAN type interfaces." {...help}>
                  {select("gateway", [["none", "Disabled"], ...(data.gateways4 ?? []).map((gw) => [gw.name, `${gw.name} - ${gw.gateway}`])])}
                </Row>
              </Section>
            ) : null}
            {type === "dhcp" ? (
              <Section title="DHCP client configuration">
                <Row label="Configuration Mode" help="The basic mode auto-configures DHCP using default values and optional user input. The advanced mode does not provide any default values, you will need to fill out any values you would like to use. The configuration file override mode may point to a fully customised file on the system instead." {...help}>
                  <div className="ifc-radios">
                    {[["basic", "Basic"], ["advanced", "Advanced"], ["file", "Override"]].map(([mode, label]) => (
                      <label key={mode}><input type="radio" checked={dhcpMode === mode} onChange={() => setMode("adv_dhcp", mode)} /> {label}</label>
                    ))}
                  </div>
                </Row>
                <Row label="Alias IPv4 address" hidden={dhcpMode !== "basic"} help="The value in this field is used as a fixed alias IPv4 address by the DHCP client." {...help}>
                  <div className="with-button">{text("alias-address")}{select("alias-subnet", bits(32, 1))}</div>
                </Row>
                <Row label="Reject Leases From" hidden={dhcpMode === "file"} help="If there are certain upstream DHCP servers that should be ignored, place the comma separated list of IP addresses of the DHCP servers to be ignored here. This is useful for rejecting leases from cable modems that offer private IPs when they lose upstream sync." {...help}>
                  {text("dhcprejectfrom")}
                </Row>
                <Row label="Hostname" hidden={dhcpMode === "file"} help="The value in this field is sent as the DHCP client identifier and hostname when requesting a DHCP lease. Some ISPs may require this (for client identification)." {...help}>{text("dhcphostname")}</Row>
                <Row label="Override MTU" hidden={dhcpMode === "file"} help="An ISP may incorrectly set an MTU value which can cause intermittent network disruption. By default this value will be ignored. Unsetting this option will allow to apply the MTU supplied by the ISP instead." {...help}>
                  {check("dhcpoverridemtu", "Override MTU")}
                </Row>
                <Row label="Use VLAN priority" hidden={dhcpMode === "file"} help="Certain ISPs may require that DHCPv4 requests are sent with a specific VLAN priority." {...help}>{select("dhcpvlanprio", priorities)}</Row>
                {dhcpMode === "advanced" ? (
                  <>
                    <Row label="Protocol Timing" help="The values in these fields are DHCP protocol timings used when requesting a lease." {...help}>
                      <div className="ifc-grid2">
                        {[["Timeout", 0], ["Retry", 1], ["Select Timeout", 2], ["Reboot", 3], ["Backoff Cutoff", 4], ["Initial Interval", 5]].map(([label, index]) => (
                          <label key={label}><span>{label}</span>{text(PT_FIELDS[index])}</label>
                        ))}
                      </div>
                      <div className="ifc-radios">
                        <span className="faint">Presets:</span>
                        {[["DHCP", "FreeBSD Default"], ["Clear", "Clear"], ["OPNsense", "OPNsense Default"], ["SavedCfg", "Saved Cfg"]].map(([value, label]) => (
                          <label key={value}>
                            <input
                              type="radio"
                              checked={form.adv_dhcp_pt_values === value}
                              onChange={() =>
                                setForm((current) => {
                                  const values = PT_PRESETS[value] ?? PT_FIELDS.map((key) => data.interface?.[key] ?? "");
                                  const next = { ...current, adv_dhcp_pt_values: value };
                                  PT_FIELDS.forEach((key, index) => { next[key] = values[index] ?? ""; });
                                  return next;
                                })
                              }
                            />{" "}
                            {label}
                          </label>
                        ))}
                      </div>
                    </Row>
                    <Row label="Lease Requirements" help="More detailed information about lease requirements and requests can be found in the FreeBSD Manual (dhclient.conf)." {...help}>
                      <div className="ifc-stack">
                        <label><span>Send Options</span>{text("adv_dhcp_send_options")}</label>
                        <label><span>Request Options</span>{text("adv_dhcp_request_options")}</label>
                        <label><span>Require Options</span>{text("adv_dhcp_required_options")}</label>
                      </div>
                    </Row>
                    <Row label="Option Modifiers" help="The values in this field are DHCP option modifiers applied to obtained DHCP lease. [modifier option declaration [, ...]] modifiers: (default, supersede, prepend, append)" {...help}>{text("adv_dhcp_option_modifiers")}</Row>
                  </>
                ) : null}
                <Row label="Configuration File Override" hidden={dhcpMode !== "file"} help="The value in this field is the full absolute path to a DHCP client configuration file." {...help}>{text("adv_dhcp_config_file_override_path")}</Row>
              </Section>
            ) : null}
            {["ppp", "pppoe", "pptp", "l2tp"].includes(type) ? (
              <Section title="Point-to-Point configuration">
                <Row label="Modem Port"><p className="field-static mono">{form.ports}</p></Row>
                <Row label="Advanced">
                  <p className="field-static">
                    <a href={`#/interfaces_ppps.php`}>Click here</a> for PPP-specific configuration options. Save first if you made changes.
                  </p>
                </Row>
              </Section>
            ) : null}
            {type6 === "staticv6" ? (
              <Section title="Static IPv6 configuration">
                <Row label="IPv6 address"><div className="with-button">{text("ipaddrv6")}{select("subnetv6", bits(128, 1))}</div></Row>
                <Row label="IPv6 gateway rules" help="Select a gateway from the list to reply the incoming packets to the proper next hop on their way back. This is typically disabled for LAN type interfaces." {...help}>
                  {select("gatewayv6", [["none", "Disabled"], ...(data.gateways6 ?? []).map((gw) => [gw.name, `${gw.name} - ${gw.gateway}`])])}
                </Row>
              </Section>
            ) : null}
            {type6 === "dhcp6" ? (
              <Section title="DHCPv6 client configuration">
                <Row label="Use VLAN priority" help="Certain ISPs may require that DHCPv6 requests are sent with a specific VLAN priority." {...help}>{select("dhcp6vlanprio", priorities)}</Row>
                <Row label="Configuration Mode" help="The basic mode auto-configures DHCP using default values and optional user input. The advanced mode does not provide any default values, you will need to fill out any values you would like to use. The configuration file override mode may point to a fully customised file on the system instead." {...help}>
                  <div className="ifc-radios">
                    {[["basic", "Basic"], ["advanced", "Advanced"], ["file", "Override"]].map(([mode, label]) => (
                      <label key={mode}><input type="radio" checked={dhcp6Mode === mode} onChange={() => setMode("adv_dhcp6", mode)} /> {label}</label>
                    ))}
                  </div>
                </Row>
                {dhcp6Mode === "basic" ? (
                  <>
                    <Row label="Prefix delegation size" help="The value in this field is the delegated prefix length provided by the DHCPv6 server." {...help}>{select("dhcp6-ia-pd-len", PD_LEN)}</Row>
                    <Row label="Request prefix only" help="Only request an IPv6 prefix; do not request an IPv6 address." {...help}>{check("dhcp6prefixonly", "Request prefix only")}</Row>
                    <Row label="Request DNS configuration" help="Request DNS configuration from the server." {...help}>{check("dhcp6_request_dns", "Request DNS configuration")}</Row>
                    <Row label="Send prefix hint" help="Send an IPv6 prefix hint to indicate the desired prefix size for delegation" {...help}>{check("dhcp6-ia-pd-send-hint", "Send prefix hint")}</Row>
                    <Row label="Send rapid commit" help="Send a rapid-commit option in solicit messages and wait for an immediate reply instead of advertisements." {...help}>{check("dhcp6_rapid_commit", "Send rapid commit")}</Row>
                  </>
                ) : null}
                {dhcp6Mode !== "file" ? (
                  <>
                    <Row label="Optional prefix ID" help="The value in this field is the delegated hexadecimal IPv6 prefix ID. This determines the configurable /64 network ID based on the dynamic IPv6 connection." {...help}>{text("dhcp6-prefix-id--hex")}</Row>
                    <Row label="Optional interface ID" help="The value in this field is the numeric IPv6 interface ID used to construct the lower part of the resulting IPv6 prefix address. Setting a hex value will use that fixed value in its lower address part." {...help}>{text("dhcp6_ifid--hex")}</Row>
                  </>
                ) : null}
                <Row label="Optional prefix IAID" hidden={dhcp6Mode !== "basic"} help="The ID to use for prefix request identity association if required to be non-standard." {...help}>{text("dhcp6_assoc_pd", { placeholder: data.dhcpv6_id })}</Row>
                {dhcp6Mode === "advanced" ? (
                  <>
                    <Row label="Interface Statement">
                      <div className="ifc-stack">
                        <label><span>Send Options</span>{text("adv_dhcp6_interface_statement_send_options")}</label>
                        <label><span>Request Options</span>{text("adv_dhcp6_interface_statement_request_options")}</label>
                        <label><span>Script</span>{text("adv_dhcp6_interface_statement_script")}</label>
                        {check("adv_dhcp6_interface_statement_information_only_enable", "Information Only")}
                      </div>
                    </Row>
                    <Row label="Identity Association">
                      <div className="ifc-stack">
                        {check("adv_dhcp6_id_assoc_statement_address_enable", "Non-Temporary Address Allocation")}
                        {form.adv_dhcp6_id_assoc_statement_address_enable ? (
                          <div className="ifc-grid2">
                            <label><span>ID</span>{text("adv_dhcp6_id_assoc_statement_address_id")}</label>
                            <label><span>IPv6-address</span>{text("adv_dhcp6_id_assoc_statement_address")}</label>
                            <label><span>Preferred Lifetime</span>{text("adv_dhcp6_id_assoc_statement_address_pltime")}</label>
                            <label><span>Valid Time</span>{text("adv_dhcp6_id_assoc_statement_address_vltime")}</label>
                          </div>
                        ) : null}
                        {check("adv_dhcp6_id_assoc_statement_prefix_enable", "Prefix Delegation")}
                        {form.adv_dhcp6_id_assoc_statement_prefix_enable ? (
                          <div className="ifc-grid2">
                            <label><span>ID</span>{text("adv_dhcp6_id_assoc_statement_prefix_id")}</label>
                            <label><span>IPv6-Prefix</span>{text("adv_dhcp6_id_assoc_statement_prefix")}</label>
                            <label><span>Preferred Lifetime</span>{text("adv_dhcp6_id_assoc_statement_prefix_pltime")}</label>
                            <label><span>Valid Time</span>{text("adv_dhcp6_id_assoc_statement_prefix_vltime")}</label>
                          </div>
                        ) : null}
                      </div>
                    </Row>
                    <Row label="Prefix Interface">
                      <div className="ifc-grid2"><label><span>Site-Level Aggregation Length</span>{text("adv_dhcp6_prefix_interface_statement_sla_len")}</label></div>
                    </Row>
                    <Row label="Authentication">
                      <div className="ifc-grid2">
                        <label><span>authname</span>{text("adv_dhcp6_authentication_statement_authname")}</label>
                        <label><span>protocol</span>{text("adv_dhcp6_authentication_statement_protocol")}</label>
                        <label><span>Algorithm</span>{text("adv_dhcp6_authentication_statement_algorithm")}</label>
                        <label><span>rdm</span>{text("adv_dhcp6_authentication_statement_rdm")}</label>
                      </div>
                    </Row>
                    <Row label="Keyinfo">
                      <div className="ifc-grid2">
                        <label><span>keyname</span>{text("adv_dhcp6_key_info_statement_keyname")}</label>
                        <label><span>realm</span>{text("adv_dhcp6_key_info_statement_realm")}</label>
                        <label><span>keyid</span>{text("adv_dhcp6_key_info_statement_keyid")}</label>
                        <label><span>secret</span>{text("adv_dhcp6_key_info_statement_secret")}</label>
                        <label><span>expire</span>{text("adv_dhcp6_key_info_statement_expire")}</label>
                      </div>
                    </Row>
                  </>
                ) : null}
                <Row label="Configuration File Override" hidden={dhcp6Mode !== "file"} help="The value in this field is the full absolute path to a DHCP client configuration file." {...help}>{text("adv_dhcp6_config_file_override_path")}</Row>
              </Section>
            ) : null}
            {type6 === "6rd" ? (
              <Section title="6RD Rapid Deployment">
                <Row label="6RD prefix" help="The value in this field is the 6RD IPv6 prefix assigned by your ISP. e.g. '2001:db8::/32'" {...help}>{text("prefix-6rd")}</Row>
                <Row label="6RD Border Relay" help="The value in this field is 6RD IPv4 gateway address assigned by your ISP" {...help}>{text("gateway-6rd")}</Row>
                <Row label="6RD IPv4 Prefix length" help="The value in this field is the 6RD IPv4 prefix length. A value of 0 means we embed the entire IPv4 address in the 6RD prefix." {...help}>
                  {select("prefix-6rd-v4plen", Array.from({ length: 33 }, (_, index) => [String(index), `${index} bits`]))}
                </Row>
                <Row label="6RD IPv4 Prefix address" help="The value in this field is the 6RD IPv4 prefix address. Optionally overrides the automatic detection." {...help}>{text("prefix-6rd-v4addr", { placeholder: "Auto-detect" })}</Row>
              </Section>
            ) : null}
            {type6 === "idassoc6" ? <Section title="IPv6 Identity Association">{track("idassoc6")}</Section> : null}
            {type6 === "track6" ? <Section title="Track IPv6 Interface">{track("track6")}</Section> : null}
            {data.wireless_form ? (
              <WirelessSections form={form} set={set} info={data.wireless_form} text={text} check={check} select={select} Row={Row} Section={Section} help={help} />
            ) : null}
          </>
        ) : null}
        <div className="ifc-apply">
          <span />
          <button type="button" className="btn primary" disabled={pending} onClick={save}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Save
          </button>
          {/* #cancel: window.location.href = '/interfaces.php' */}
          <button type="button" className="btn" onClick={() => go("/interfaces.php")}>Cancel</button>
        </div>
      </section>
    </>
  );
}
