// Interfaces pages ported from the PHP GUI (OPNsense 26.7).
//
// pages: OPNsense menu URL -> { feature, parts }. Entries here override
//   ui/src/pages.js. A part may be a string (see pages.js) or an object
//   { type, ... }: "form" with { form }, "grid" with { spec }, "read" with
//   { read }, or the name of a component in `parts` below.
// parts: component name -> React component, rendered as <Component {...part} feature={feature} />.
import { DeviceGrid, VipGrid } from "./interfaces/devices.jsx";
import { ArpTable, NdpTable, Netstat, VipStatus } from "./interfaces/diag.jsx";
import { InterfacePage } from "./interfaces/ifpage.jsx";
import { Ppps, TapNotIn267, Wireless } from "./interfaces/legacy.jsx";
import { LogScope } from "./firewall/logs.jsx";

/** log.volt for core/hostwatch (default severity Warning), the same view as the firewall logs. */
const HostwatchLog = () => <LogScope module="core" scope="hostwatch" defaultSeverity="Warning" />;
import { Overview } from "./interfaces/overview.jsx";
import { WirelessStatus } from "./interfaces/wirelessStatus.jsx";
import { HostwatchPage, InterfaceSettings } from "./interfaces/settings.jsx";
import { DnsLookup, PacketCapture, Ping, PortProbe, Traceroute } from "./interfaces/tools.jsx";

const page = (type, props = {}) => ({ feature: null, parts: [{ type, ...props }] });

export const pages = {
  "/ui/interfaces/assignment": page("ifcDevice", { device: "assignment" }),
  "/ui/interfaces/bridge": page("ifcDevice", { device: "bridge" }),
  "/ui/interfaces/gif": page("ifcDevice", { device: "gif" }),
  "/ui/interfaces/gre": page("ifcDevice", { device: "gre" }),
  "/ui/interfaces/lagg": page("ifcDevice", { device: "lagg" }),
  "/ui/interfaces/loopback": page("ifcDevice", { device: "loopback" }),
  "/ui/interfaces/vlan": page("ifcDevice", { device: "vlan" }),
  "/ui/interfaces/vxlan": page("ifcDevice", { device: "vxlan" }),
  "/ui/interfaces/neighbor": page("ifcDevice", { device: "neighbor" }),
  "/ui/interfaces/vip": page("ifcVip"),
  "/ui/interfaces/settings": page("ifcSettings"),
  "/ui/hostdiscovery/settings": page("ifcHostwatch"),
  "/ui/hostdiscovery/settings#settings": page("ifcHostwatch", { tab: "settings" }),
  "/ui/hostdiscovery/settings#hosts": page("ifcHostwatch", { tab: "hosts" }),
  "/ui/diagnostics/log/core/hostwatch": page("ifcHostwatchLog"),
  "/ui/interfaces/overview": page("ifcOverview"),
  "/ui/diagnostics/interface/vip": page("ifcVipStatus"),
  "/ui/diagnostics/interface/arp": page("ifcArp"),
  "/ui/diagnostics/interface/ndp": page("ifcNdp"),
  "/ui/diagnostics/interface/netstat": page("ifcNetstat"),
  "/ui/diagnostics/ping": page("ifcPing"),
  "/ui/diagnostics/traceroute": page("ifcTraceroute"),
  "/ui/diagnostics/dns_diagnostics": page("ifcDns"),
  "/ui/diagnostics/portprobe": page("ifcPortprobe"),
  "/ui/diagnostics/packet_capture": page("ifcCapture"),
  "/interfaces_ppps.php": page("ifcPpps"),
  "/ui/interfaces/wireless": page("ifcWireless"),
  "/interfaces_wireless.php": page("ifcWireless"),
  "/ui/interfaces/tap": page("ifcTap"),
  // status_wireless.php?if=<if> (the menu adds one entry per wireless interface).
  "/status_wireless.php": { ...page("ifcWirelessStatus"), trail: ["Interfaces", "Wireless", "Status"] },
};

// interfaces.php?if=<name> (the [LAN]/[OPTn] entries; not in the generated menu).
for (const name of ["lan", "wan", ...Array.from({ length: 16 }, (_, index) => `opt${index + 1}`)]) {
  pages[`/interfaces.php?if=${name}`] = page("ifcInterface", { ifname: name });
}

export const parts = {
  ifcDevice: DeviceGrid,
  ifcVip: VipGrid,
  ifcSettings: InterfaceSettings,
  ifcHostwatch: HostwatchPage,
  ifcHostwatchLog: HostwatchLog,
  ifcOverview: Overview,
  ifcVipStatus: VipStatus,
  ifcArp: ArpTable,
  ifcNdp: NdpTable,
  ifcNetstat: Netstat,
  ifcPing: Ping,
  ifcTraceroute: Traceroute,
  ifcDns: DnsLookup,
  ifcPortprobe: PortProbe,
  ifcCapture: PacketCapture,
  ifcPpps: Ppps,
  ifcWireless: Wireless,
  ifcTap: TapNotIn267,
  ifcInterface: InterfacePage,
  ifcWirelessStatus: WirelessStatus,
};
