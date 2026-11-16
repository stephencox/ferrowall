// Services pages ported from the PHP GUI.
//
// pages: OPNsense menu URL -> { feature, parts }. Entries here override
//   ui/src/pages.js. A part may be a string (see pages.js) or an object
//   { type, ... }: "form" with { form }, "grid" with { spec }, "read" with
//   { read }, or the name of a component in `parts` below.
// parts: component name -> React component, rendered as <Component {...part} feature={feature} />.
//
// The components live in ./services/: kit.jsx speaks the PHP API shapes
// (getNodes, searchBase, service controller), forms.json is the 26.7 form XML.
import * as unbound from "./services/unbound.jsx";
import * as dnsmasq from "./services/dnsmasq.jsx";
import * as kea from "./services/kea.jsx";
import * as monit from "./services/monit.jsx";
import * as ids from "./services/ids.jsx";
import * as captive from "./services/captive.jsx";
import * as misc from "./services/misc.jsx";
import * as ntp from "./services/ntp.jsx";
import { OpenDns } from "./services/opendns.jsx";
import { LogView } from "./services/logs.jsx";

const page = (feature, type, extra = {}) => ({ feature, parts: [{ type, ...extra }] });
const log = (scope) => page(null, "svcLog", { scope });
const tab = (name) => page("dnsmasq", "svcDnsmasqTab", { tab: name });

export const pages = {
  // /ui/diagnostics/log/core without a scope: LogController shows the "core" log.
  "/ui/diagnostics/log/core": log("core"),
  // /ui/kea/dhcp: Kea's DhcpController index renders an empty page.
  "/ui/kea/dhcp": { feature: null, parts: [], trail: ["OPNsense"] },
  "/ui/captiveportal": page("other-services", "svcCaptiveAdmin"),
  "/ui/captiveportal/session": page("other-services", "svcCaptiveSessions"),
  "/ui/captiveportal/voucher": page("other-services", "svcCaptiveVouchers"),
  "/ui/diagnostics/log/core/portalauth": log("portalauth"),
  "/services_opendns.php": page("opendns", "svcOpenDns"),
  "/ui/dhcrelay/relay": page("dhcrelay", "svcDhcRelay"),
  "/ui/diagnostics/log/core/dhcrelay": log("dhcrelay"),
  "/ui/dnsmasq/settings#general": tab("general"),
  "/ui/dnsmasq/settings#domains": tab("domains"),
  "/ui/dnsmasq/settings#hosts": tab("hosts"),
  "/ui/dnsmasq/settings#dhcpranges": tab("dhcpranges"),
  "/ui/dnsmasq/settings#dhcpoptions": tab("dhcpoptions"),
  "/ui/dnsmasq/settings#dhcpboot": tab("dhcpboot"),
  "/ui/dnsmasq/settings#dhcptags": tab("dhcptags"),
  "/ui/dnsmasq/leases": page("dnsmasq", "svcDnsmasqLeases"),
  "/ui/diagnostics/log/core/dnsmasq": log("dnsmasq"),
  "/ui/ids": page("ids", "svcIdsAdmin"),
  "/ui/ids/policy": page("ids", "svcIdsPolicy"),
  "/ui/diagnostics/log/core/suricata": log("suricata"),
  "/ui/kea/dhcp/ddns": page("kea", "svcKeaDdns"),
  "/ui/kea/dhcp/ctrl_agent": page("kea", "svcKeaCtrlAgent"),
  "/ui/kea/dhcp/v4": page("kea", "svcKeaV4"),
  "/ui/kea/dhcp/v6": page("kea", "svcKeaV6"),
  "/ui/kea/dhcp/leases4": page("kea", "svcKeaLeases4"),
  "/ui/kea/dhcp/leases6": page("kea", "svcKeaLeases6"),
  "/ui/diagnostics/log/core/kea": log("kea"),
  "/ui/diagnostics/log/core/monit": log("monit"),
  "/ui/monit": page("monit", "svcMonitSettings"),
  "/ui/monit/status": page("monit", "svcMonitStatus"),
  "/services_ntpd.php": page("ntp", "svcNtpGeneral"),
  "/services_ntpd_gps.php": page("ntp", "svcNtpGps"),
  "/services_ntpd_pps.php": page("ntp", "svcNtpPps"),
  "/ui/ntpd/status": page("ntp", "svcNtpStatus"),
  "/ui/diagnostics/log/core/ntpd": log("ntpd"),
  "/ui/radvd/settings": page("radvd", "svcRadvd"),
  "/ui/unbound/general": page("unbound", "svcUnboundGeneral"),
  "/ui/unbound/overrides": page("unbound", "svcUnboundOverrides"),
  "/ui/unbound/advanced": page("unbound", "svcUnboundAdvanced"),
  "/ui/unbound/acl": page("unbound", "svcUnboundAcl"),
  "/ui/unbound/dnsbl/index": page("unbound", "svcUnboundDnsbl"),
  "/ui/unbound/forward": page("unbound", "svcUnboundForward"),
  "/ui/unbound/dot": page("unbound", "svcUnboundDot"),
  "/ui/unbound/stats": page("unbound", "svcUnboundStats"),
  "/ui/diagnostics/log/core/resolver": log("resolver"),
};

export const parts = {
  svcLog: ({ scope }) => <LogView scope={scope} />,
  svcUnboundGeneral: unbound.UnboundGeneral,
  svcUnboundOverrides: unbound.UnboundOverrides,
  svcUnboundAdvanced: unbound.UnboundAdvanced,
  svcUnboundAcl: unbound.UnboundAcl,
  svcUnboundDnsbl: unbound.UnboundDnsbl,
  svcUnboundForward: unbound.UnboundForward,
  svcUnboundDot: unbound.UnboundDot,
  svcUnboundStats: unbound.UnboundStats,
  svcDnsmasqTab: ({ tab: name }) => <dnsmasq.DnsmasqPage tab={name} />,
  svcDnsmasqLeases: dnsmasq.DnsmasqLeases,
  svcKeaDdns: kea.KeaDdns,
  svcKeaCtrlAgent: kea.KeaCtrlAgent,
  svcKeaV4: kea.KeaV4,
  svcKeaV6: kea.KeaV6,
  svcKeaLeases4: kea.KeaLeases4,
  svcKeaLeases6: kea.KeaLeases6,
  svcMonitSettings: monit.MonitSettings,
  svcMonitStatus: monit.MonitStatus,
  svcIdsAdmin: ids.IdsAdmin,
  svcIdsPolicy: ids.IdsPolicy,
  svcCaptiveAdmin: captive.CaptiveAdmin,
  svcCaptiveSessions: captive.CaptiveSessions,
  svcCaptiveVouchers: captive.CaptiveVouchers,
  svcDhcRelay: misc.DhcRelay,
  svcRadvd: misc.Radvd,
  svcNtpStatus: misc.NtpStatus,
  svcNtpGeneral: ntp.NtpGeneral,
  svcOpenDns: OpenDns,
  svcNtpGps: ntp.NtpGps,
  svcNtpPps: ntp.NtpPps,
};
