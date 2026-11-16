// The two wireless tables of interfaces.php?if=<name> (26.7): "Common wireless
// configuration" and "Network-specific wireless configuration", with the
// page's toggle_wirelesscfg() show/hide rules. Lists come from the API's
// `wireless_form` (live channel list, capabilities, antenna sysctls,
// /etc/regdomain.xml, CAs and client certificates), see ifwireless.rs.

/** Checkbox inputs of the wireless tables (posted with their value only when checked). */
export const WIRELESS_CHECKBOXES = {
  persistcommonwireless: "yes", apbridge_enable: "yes", wme_enable: "yes", hidessid_enable: "yes", wep_enable: "yes", wpa_enable: "yes",
  wpa_strict_rekey: "yes", ieee8021x: "yes", rsn_preauth: "yes",
};

/** `$pconfig` keys the page reads but does not render (never posted). */
export const WIRELESS_UNRENDERED = ["authmode", "mac_acl", "debug_mode", "macaddr_acl", "ext_wpa_sw", "mac_acl_enable"];

const TEXTS = ["ssid", "key1", "key2", "key3", "key4", "identity", "passphrase", "auth_server_addr", "auth_server_port", "auth_server_shared_secret",
  "auth_server_addr2", "auth_server_port2", "auth_server_shared_secret2"];

export const PROTMODES = [["off", "Protection mode off"], ["cts", "Protection mode CTS to self"], ["rtscts", "Protection mode RTS and CTS"]];
export const TXPOWER = [["", "default"], ...Array.from({ length: 99 }, (_, index) => [String(99 - index), String(99 - index)])];
const WPA_MODES = [["1", "WPA"], ["2", "WPA2"], ["3", "Both"]];
const KEY_MGMT = [["WPA-PSK", "Pre-Shared Key"], ["WPA-EAP", "Extensible Authentication Protocol (EAP)"], ["WPA-PSK WPA-EAP", "Both"]];
const EAP_METHODS = [["PEAP", "Protected Extensible Authentication Protocol (PEAP)"], ["TLS", "Transport Layer Security (TLS)"], ["TTLS", "Tunneled Transport Layer Security (TTLS)"]];
const P2_AUTH = [["MD5", "MD5"], ["MSCHAPv2", "MSCHAPv2"]];
const AUTH_ALGS = [["1", "Open System Authentication"], ["2", "Shared Key Authentication"], ["3", "Both"]];
const PAIRWISE = [["CCMP TKIP", "Both"], ["CCMP", "AES (recommended)"], ["TKIP", "TKIP"]];
const LOCATIONS = [["", "Default"], ["indoor", "Indoor"], ["outdoor", "Outdoor"], ["anywhere", "Anywhere"]];
const ANTENNA = [["", "Default"], ["0", "Auto"], ["1", "#1"], ["2", "#2"]];
const DIVERSITY = [["", "Default"], ["0", "Off"], ["1", "On"]];

/** Select options the page renders for each wireless select. */
function selects(info) {
  const options = {
    mode: info.modes ?? [["bss", "Infrastructure (BSS)"]],
    channel: [["0", "Auto"], ...(info.channels ?? [])],
    txpower: TXPOWER,
    regdomain: [["", "Default"], ...(info.regdomains ?? [])],
    regcountry: [["", "Default"], ...(info.countries ?? [])],
    reglocation: LOCATIONS,
    wpa_mode: WPA_MODES, wpa_key_mgmt: KEY_MGMT, wpa_eap_method: EAP_METHODS, wpa_eap_p2_auth: P2_AUTH,
    wpa_eap_cacertref: [["", "Do not verify server"], ...(info.cas ?? [])],
    wpa_eap_cltcertref: [["", "none"], ...(info.certs ?? [])],
    auth_algs: AUTH_ALGS, wpa_pairwise: PAIRWISE,
  };
  if ((info.standards ?? []).length) options.standard = info.standards;
  if (info.protmode) options.protmode = PROTMODES;
  if (info.puremode === "select") options.puremode = [["any", "Any"], ...(info.puremode_11g ? [["11g", "802.11g"]] : []), ["11n", "802.11n"]];
  if (info.antenna?.diversity) options.diversity = DIVERSITY;
  if (info.antenna?.txantenna) options.txantenna = ANTENNA;
  if (info.antenna?.rxantenna) options.rxantenna = ANTENNA;
  return options;
}

/** Initial input values: a select without a matching option shows (and posts) its first one. */
export function wirelessForm(form, info) {
  const next = { ...form };
  for (const [key, options] of Object.entries(selects(info))) {
    if (!options.some(([value]) => value === next[key])) next[key] = options[0]?.[0] ?? "";
  }
  if (!info.protmode) next.protmode = "off";
  if (info.puremode === "checkbox") next.puremode = form.puremode === "11g" ? "11g" : "";
  if (!next.wpa_group_rekey) next.wpa_group_rekey = "60";
  if (!next.wpa_gmk_rekey) next.wpa_gmk_rekey = "3600";
  for (const key of TEXTS) next[key] = next[key] ?? "";
  next.txkey = form.txkey ? String(form.txkey) : "";
  return next;
}

/** Drop what the page does not post: unrendered keys, absent selects, an unset radio / unchecked 11g box. */
export function wirelessPost(body, info) {
  for (const key of WIRELESS_UNRENDERED) delete body[key];
  const options = selects(info);
  for (const key of ["standard", "diversity", "txantenna", "rxantenna"]) if (!(key in options)) delete body[key];
  if (info.puremode === "none" || (info.puremode === "checkbox" && body.puremode !== "11g")) delete body.puremode;
  if (!body.txkey) delete body.txkey;
  return body;
}

export function WirelessSections({ form, set, info, text, check, select, Row, Section, help }) {
  const options = selects(info);
  const mode = form.mode;
  const wpa = Boolean(form.wpa_enable);
  const eap = wpa && form.wpa_key_mgmt === "WPA-EAP" && mode === "bss";
  const ieee = mode === "hostap" && wpa && Boolean(form.ieee8021x);
  const sel = (key) => (options[key] ? select(key, options[key]) : null);
  return (
    <>
      <Section title={`Common wireless configuration - Settings apply to all wireless networks on ${info.base ?? ""}`}>
        <Row label="Persist common settings" help="Enabling this preserves the common wireless configuration through interface deletions and reassignments." {...help}>
          {check("persistcommonwireless", "Persist common settings")}
        </Row>
        <Row label="Standard">
          {options.standard ? select("standard", options.standard.map(([value]) => [value, `802.${value}`])) : <select disabled aria-label="Standard" />}
        </Row>
        <Row label="802.11g OFDM Protection Mode" hidden={!info.protmode} help="For IEEE 802.11g, use the specified technique for protecting OFDM frames in a mixed 11b/11g network." {...help}>{sel("protmode")}</Row>
        <Row label="Transmit power" help="Typically only a few discreet power settings are available and the driver will use the setting closest to the specified value. Not all adapters support changing the transmit power setting." {...help}>{sel("txpower")}</Row>
        <Row label="Channel" help="Legend: wireless standards - channel # (frequency @ max TX power / TX power allowed in reg. domain) Not all channels may be supported by your card. Auto may override the wireless standard selected above." {...help}>{sel("channel")}</Row>
        <Row label="Antenna settings" hidden={!(options.diversity || options.txantenna || options.rxantenna)} help="Note: The antenna numbers do not always match up with the labels on the card." {...help}>
          <div className="ifc-grid2">
            {options.diversity ? <label><span>Diversity</span>{sel("diversity")}</label> : null}
            {options.txantenna ? <label><span>Transmit antenna</span>{sel("txantenna")}</label> : null}
            {options.rxantenna ? <label><span>Receive antenna</span>{sel("rxantenna")}</label> : null}
          </div>
        </Row>
        <Row label="Regulatory settings" help={'Some cards have a default that is not recognized and require changing the regulatory domain to one in this list for the changes to other regulatory settings to work. Any country setting other than "Default" will override the regulatory domain setting. These settings may affect which channels are available and the maximum transmit power allowed on those channels. Using the correct settings to comply with local regulatory requirements is recommended. All wireless networks on this interface will be temporarily brought down when changing regulatory settings. Some of the regulatory domains or country codes may not be allowed by some cards. These settings may not be able to add additional channels that are not already supported.'} {...help}>
          <div className="ifc-stack">
            <label><span>Regulatory domain</span>{sel("regdomain")}</label>
            <label><span>Country (listed with country code and regulatory domain)</span>{sel("regcountry")}</label>
            <label><span>Location</span>{sel("reglocation")}</label>
          </div>
        </Row>
      </Section>
      <Section title="Network-specific wireless configuration">
        <Row label="Mode">{sel("mode")}</Row>
        <Row label="SSID" help="Note: Only required in Access Point mode. If left blank in Ad-hoc or Infrastructure mode, this interface will connect to any available SSID" {...help}>{text("ssid")}</Row>
        {info.puremode === "select" ? (
          <Row label="Minimum standard" help="When operating as an access point, allow only stations capable of the selected wireless standard to associate (stations not capable are not permitted to associate)." {...help}>{sel("puremode")}</Row>
        ) : null}
        {info.puremode === "checkbox" ? (
          <Row label="802.11g only" help="When operating as an access point in 802.11g mode, allow only 11g-capable stations to associate (11b-only stations are not permitted to associate)." {...help}>
            <label className="inline-switch">
              <input type="checkbox" checked={form.puremode === "11g"} onChange={(event) => set("puremode", event.target.checked ? "11g" : "")} /> 802.11g only
            </label>
          </Row>
        ) : null}
        <Row label="Allow intra-BSS communication" hidden={mode !== "hostap"} help="When operating as an access point, enable this if you want to pass packets between wireless clients directly. Disabling the internal bridging is useful when traffic is to be processed with packet filtering." {...help}>
          {check("apbridge_enable", "Allow intra-BSS communication")}
        </Row>
        <Row label="Enable WME" help="Setting this option will force the card to use WME (wireless QoS)." {...help}>{check("wme_enable", "Enable WME")}</Row>
        <Row label="Enable Hide SSID" hidden={mode !== "hostap" && mode !== "adhoc"} help="Setting this option will force the card to NOT broadcast its SSID (this might create problems for some clients)." {...help}>
          {check("hidessid_enable", "Enable Hide SSID")}
        </Row>
        <Row label="WEP" help="40 (64) bit keys may be entered as 5 ASCII characters or 10 hex digits preceded by '0x'. 104 (128) bit keys may be entered as 13 ASCII characters or 26 hex digits preceded by '0x'." {...help}>
          {check("wep_enable", "Enable WEP")}
          {form.wep_enable ? (
            <table className="ifc-wep">
              <thead><tr><th /><th /><th>TX key</th></tr></thead>
              <tbody>
                {[1, 2, 3, 4].map((index) => (
                  <tr key={index}>
                    <td>{`Key ${index}:`}</td>
                    <td>{text(`key${index}`)}</td>
                    <td><input type="radio" name="txkey" aria-label={`TX key ${index}`} checked={form.txkey === String(index)} onChange={() => set("txkey", String(index))} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : null}
        </Row>
        <Row label="WPA">{check("wpa_enable", "Enable WPA")}</Row>
        <Row label="WPA EAP Identity" hidden={!eap} help="Only relevant when Extended Authentication Protocol (EAP) is used." {...help}>{text("identity")}</Row>
        <Row label="WPA Pre-Shared Key/EAP Password" hidden={!wpa} help="Passphrase must be from 8 to 63 characters." {...help}>{text("passphrase")}</Row>
        <Row label="WPA Mode" hidden={!wpa}>{sel("wpa_mode")}</Row>
        <Row label="WPA Key Management Mode" hidden={!wpa}>{sel("wpa_key_mgmt")}</Row>
        <Row label="EAP Method" hidden={!eap} help="Note: Only relevant for infrastructure mode (BSS) and if Extensible Authentication Protocol (EAP) is used for key management." {...help}>{sel("wpa_eap_method")}</Row>
        <Row label="EAP Phase 2 Authentication" hidden={!eap} help="Note: Only relevant for infrastructure mode (BSS) and if Extensible Authentication Protocol (EAP) is used for key management." {...help}>{sel("wpa_eap_p2_auth")}</Row>
        <Row label="EAP TLS CA Certificate" hidden={!eap} help="Certificate authority used to verify the access point's TLS certificate. Only relevant for infrastructure mode (BSS) if Extensible Authentication Protocol (EAP) is used for key management. The certificate authority manager can be used to create or import certificat authorities if required." {...help}>
          {sel("wpa_eap_cacertref")}
        </Row>
        <Row label="EAP TLS Client Certificate" hidden={!eap} help="Certificate used for authentication towards the access point. Only relevant for infrastructure mode (BSS) if EAP with TLS is used for key management. The certificate manager can be used to create or import certificates if required." {...help}>
          {sel("wpa_eap_cltcertref")}
        </Row>
        <Row label="Access Point Authentication" hidden={mode !== "hostap"} help="Note: Shared Key Authentication requires WEP. Only relevant for access point mode." {...help}>{sel("auth_algs")}</Row>
        <Row label="WPA Pairwise" hidden={!wpa}>{sel("wpa_pairwise")}</Row>
        <Row label="Key Rotation" hidden={!wpa} help="Allowed values are 1-9999 but should not be longer than Master Key Regeneration time." {...help}>{text("wpa_group_rekey")}</Row>
        <Row label="Master Key Regeneration" hidden={!wpa} help="Allowed values are 1-9999 but should not be shorter than Key Rotation time." {...help}>{text("wpa_gmk_rekey")}</Row>
        <Row label="Strict Key Regeneration" hidden={!wpa} help="Setting this option will force the AP to rekey whenever a client disassociates." {...help}>{check("wpa_strict_rekey", "Strict Key Regeneration")}</Row>
        <Row label="Enable IEEE802.1X Authentication" hidden={!(wpa && mode === "hostap")} help={'Setting this option will enable 802.1x authentication. This option requires checking the "Enable WPA box".'} {...help}>
          {check("ieee8021x", "Enable IEEE802.1X Authentication")}
        </Row>
        <Row label="802.1X Server IP Address" hidden={!ieee} help="Enter the IP address of the 802.1X Authentication Server. This is commonly a Radius server (FreeRadius, Internet Authentication Services, etc.)" {...help}>{text("auth_server_addr")}</Row>
        <Row label="802.1X Server Port" hidden={!ieee} help="Leave blank for the default 1812 port." {...help}>{text("auth_server_port")}</Row>
        <Row label="802.1X Server Shared Secret" hidden={!ieee}>{text("auth_server_shared_secret")}</Row>
        <Row label="802.1X Server IP Address (2)" hidden={!ieee} help="Secondary 802.1X Authentication Server IP Address Enter the IP address of the 802.1X Authentication Server. This is commonly a Radius server (FreeRadius, Internet Authentication Services, etc.)" {...help}>{text("auth_server_addr2")}</Row>
        <Row label="802.1X Server Port (2)" hidden={!ieee} help="Secondary 802.1X Authentication Server Port Leave blank for the default 1812 port." {...help}>{text("auth_server_port2")}</Row>
        <Row label="802.1X Server Shared Secret (2)" hidden={!ieee} help="Secondary 802.1X Authentication Server Shared Secret" {...help}>{text("auth_server_shared_secret2")}</Row>
        <Row label="802.1X Roaming Preauth" hidden={!ieee}>{check("rsn_preauth", "802.1X Roaming Preauth")}</Row>
      </Section>
    </>
  );
}
