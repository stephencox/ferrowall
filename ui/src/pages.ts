// The pages the UI has, by their OPNsense URL: each Volt view's twin under views/ and each
// legacy page's under www/ (STYLE.md). A URL not listed here opens in the PHP GUI.
import { lazy, type ComponentType, type LazyExoticComponent } from "react";

/** A page, given its tab: the URL's fragment, as the stock pages read it. */
export type Page = ComponentType<{ tab: string }>;

/** A page's component, and, for one built with `page()`, a way to start its import early. */
export type PageEntry = LazyExoticComponent<Page> & {
  preload?: () => Promise<void>;
};

export type Pages = ReadonlyMap<string, PageEntry>;

/**
 * A page whose code `load` imports. `preload` starts the import (once: later calls give the
 * same promise) and never throws; the component renders from that same import, so a page
 * preloaded while the boot's requests are out shows without loading again.
 */
export function page(
  load: () => Promise<Page>,
): LazyExoticComponent<Page> & { preload: () => Promise<void> } {
  let imported: Promise<{ default: Page }> | undefined;
  const start = () => {
    imported ??= load().then((component) => ({ default: component }));
    return imported;
  };
  let preloaded: Promise<void> | undefined;
  // A failed import shows when the page renders, in its boundary.
  const preload = () => {
    preloaded ??= start().then(
      () => undefined,
      () => undefined,
    );
    return preloaded;
  };
  return Object.assign(lazy(start), { preload });
}

const authUser = page(() =>
  import("./views/auth/user").then((view) => view.AuthUser),
);
const trustCa = page(() =>
  import("./views/trust/ca").then((view) => view.TrustCa),
);
const trustCert = page(() =>
  import("./views/trust/cert").then((view) => view.TrustCert),
);
const trustCrl = page(() =>
  import("./views/trust/crl").then((view) => view.TrustCrl),
);
const trustSettings = page(() =>
  import("./views/trust/settings").then((view) => view.TrustSettings),
);
const authGroup = page(() =>
  import("./views/auth/group").then((view) => view.AuthGroup),
);
const authPriv = page(() =>
  import("./views/auth/priv").then((view) => view.AuthPriv),
);
const routingConfiguration = page(() =>
  import("./views/routing/configuration").then(
    (view) => view.RoutingConfiguration,
  ),
);
const routingGroups = page(() =>
  import("./views/routing/groups").then((view) => view.RoutingGroups),
);
const interfaceVlan = page(() =>
  import("./views/interface/vlan").then((view) => view.InterfaceVlan),
);
const interfaceLagg = page(() =>
  import("./views/interface/lagg").then((view) => view.InterfaceLagg),
);
const interfaceBridge = page(() =>
  import("./views/interface/bridge").then((view) => view.InterfaceBridge),
);
const interfaceGif = page(() =>
  import("./views/interface/gif").then((view) => view.InterfaceGif),
);
const interfaceGre = page(() =>
  import("./views/interface/gre").then((view) => view.InterfaceGre),
);
const interfaceLoopback = page(() =>
  import("./views/interface/loopback").then((view) => view.InterfaceLoopback),
);
const interfaceTap = page(() =>
  import("./views/interface/tap").then((view) => view.InterfaceTap),
);
const interfaceWireless = page(() =>
  import("./views/interface/wireless").then((view) => view.InterfaceWireless),
);
const interfaceVxlan = page(() =>
  import("./views/interface/vxlan").then((view) => view.InterfaceVxlan),
);
const interfaceAssignment = page(() =>
  import("./views/interface/assignment").then(
    (view) => view.InterfaceAssignment,
  ),
);
const interfaceOverview = page(() =>
  import("./views/interface/overview").then((view) => view.InterfaceOverview),
);
const interfaceSettings = page(() =>
  import("./views/interface/settings").then((view) => view.InterfaceSettings),
);
const interfaceNeighbor = page(() =>
  import("./views/interface/neighbor").then((view) => view.InterfaceNeighbor),
);
const hostdiscoverySettings = page(() =>
  import("./views/hostdiscovery/settings").then(
    (view) => view.HostdiscoverySettings,
  ),
);
const firewallAliasUtil = page(() =>
  import("./views/firewall/alias_util").then((view) => view.FirewallAliasUtil),
);
const firewallCategory = page(() =>
  import("./views/firewall/category").then((view) => view.FirewallCategory),
);
const firewallGroup = page(() =>
  import("./views/firewall/group").then((view) => view.FirewallGroup),
);
const ipsecConnections = page(() =>
  import("./views/ipsec/connections").then((view) => view.IpsecConnections),
);
const ipsecSettings = page(() =>
  import("./views/ipsec/settings").then((view) => view.IpsecSettings),
);
const ipsecTunnels = page(() =>
  import("./views/ipsec/tunnels").then((view) => view.IpsecTunnels),
);
const ipsecVti = page(() =>
  import("./views/ipsec/vti").then((view) => view.IpsecVti),
);
const ipsecSessions = page(() =>
  import("./views/ipsec/sessions").then((view) => view.IpsecSessions),
);
const ipsecLeases = page(() =>
  import("./views/ipsec/leases").then((view) => view.IpsecLeases),
);
const ipsecSad = page(() =>
  import("./views/ipsec/sad").then((view) => view.IpsecSad),
);
const ipsecSpd = page(() =>
  import("./views/ipsec/spd").then((view) => view.IpsecSpd),
);
const wireguardDiagnostics = page(() =>
  import("./views/wireguard/diagnostics").then(
    (view) => view.WireguardDiagnostics,
  ),
);
const wireguardGeneral = page(() =>
  import("./views/wireguard/general").then((view) => view.WireguardGeneral),
);
const ipsecKeyPairs = page(() =>
  import("./views/ipsec/key_pairs").then((view) => view.IpsecKeyPairs),
);
const ipsecPreSharedKeys = page(() =>
  import("./views/ipsec/pre_shared_keys").then(
    (view) => view.IpsecPreSharedKeys,
  ),
);
const openvpnClientOverwrites = page(() =>
  import("./views/openvpn/client_overwrites").then(
    (view) => view.OpenVpnClientOverwrites,
  ),
);
const openvpnExport = page(() =>
  import("./views/openvpn/export").then((view) => view.OpenVpnExport),
);
const openvpnStatus = page(() =>
  import("./views/openvpn/status").then((view) => view.OpenVpnStatus),
);
const openvpnInstances = page(() =>
  import("./views/openvpn/instances").then((view) => view.OpenVpnInstances),
);
const firewallFilter = page(() =>
  import("./views/firewall/filter_rule").then((view) => view.FirewallFilter),
);
const firewallMigration = page(() =>
  import("./views/firewall/firewall_migration").then(
    (view) => view.FirewallMigration,
  ),
);
const firewallSourceNat = page(() =>
  import("./views/firewall/nat_rule").then((view) => view.FirewallSourceNat),
);
const firewallDNat = page(() =>
  import("./views/firewall/nat_rule").then((view) => view.FirewallDNat),
);
const firewallOneToOne = page(() =>
  import("./views/firewall/nat_rule").then((view) => view.FirewallOneToOne),
);
const firewallNpt = page(() =>
  import("./views/firewall/nat_rule").then((view) => view.FirewallNpt),
);
const firewallAlias = page(() =>
  import("./views/firewall/alias").then((view) => view.FirewallAlias),
);
const interfaceVip = page(() =>
  import("./views/interface/vip").then((view) => view.InterfaceVip),
);
const diagnosticsVip = page(() =>
  import("./views/diagnostics/vip").then((view) => view.DiagnosticsVip),
);
const diagnosticsFwStates = page(() =>
  import("./views/diagnostics/fw_states").then(
    (view) => view.DiagnosticsFwStates,
  ),
);
const diagnosticsFwPftop = page(() =>
  import("./views/diagnostics/fw_pftop").then(
    (view) => view.DiagnosticsFwPftop,
  ),
);
const diagnosticsFwLog = page(() =>
  import("./views/diagnostics/fw_log").then((view) => view.DiagnosticsFwLog),
);
const diagnosticsFwStats = page(() =>
  import("./views/diagnostics/fw_stats").then(
    (view) => view.DiagnosticsFwStats,
  ),
);
const diagnosticsFwStatistics = page(() =>
  import("./views/diagnostics/treeview").then(
    (view) => view.DiagnosticsFwStatistics,
  ),
);
const trafficShaper = page(() =>
  import("./views/trafficshaper/index").then((view) => view.TrafficShaper),
);
const trafficShaperStatistics = page(() =>
  import("./views/trafficshaper/statistics").then(
    (view) => view.TrafficShaperStatistics,
  ),
);
const diagnosticsArp = page(() =>
  import("./views/diagnostics/arp").then((view) => view.DiagnosticsArp),
);
const diagnosticsNdp = page(() =>
  import("./views/diagnostics/ndp").then((view) => view.DiagnosticsNdp),
);
const diagnosticsNetstat = page(() =>
  import("./views/diagnostics/treeview").then(
    (view) => view.DiagnosticsNetstat,
  ),
);
const diagnosticsDnsDiagnostics = page(() =>
  import("./views/diagnostics/dns_diagnostics").then(
    (view) => view.DiagnosticsDnsDiagnostics,
  ),
);
const diagnosticsPortprobe = page(() =>
  import("./views/diagnostics/portprobe").then(
    (view) => view.DiagnosticsPortprobe,
  ),
);
const diagnosticsTraceroute = page(() =>
  import("./views/diagnostics/traceroute").then(
    (view) => view.DiagnosticsTraceroute,
  ),
);
const diagnosticsPing = page(() =>
  import("./views/diagnostics/ping").then((view) => view.DiagnosticsPing),
);
const diagnosticsPacketCapture = page(() =>
  import("./views/diagnostics/packetcapture").then(
    (view) => view.DiagnosticsPacketCapture,
  ),
);
const routesIndex = page(() =>
  import("./views/routes/index").then((view) => view.RoutesIndex),
);
const backupHistory = page(() =>
  import("./views/core/backup_history").then((view) => view.CoreBackupHistory),
);
const defaults = page(() =>
  import("./views/core/defaults").then((view) => view.CoreDefaults),
);
const backups = page(() =>
  import("./www/diag_backup").then((view) => view.DiagBackup),
);
const interfacesPage = page(() =>
  import("./www/interfaces").then((view) => view.Interfaces),
);
const ppps = page(() =>
  import("./www/interfaces_ppps").then((view) => view.InterfacesPpps),
);
const pppsEdit = page(() =>
  import("./www/interfaces_ppps").then((view) => view.InterfacesPppsEdit),
);
const schedules = page(() =>
  import("./www/firewall_schedule").then((view) => view.FirewallSchedule),
);
const scheduleEdit = page(() =>
  import("./www/firewall_schedule").then((view) => view.FirewallScheduleEdit),
);
const advancedFirewall = page(() =>
  import("./www/system_advanced_firewall").then(
    (view) => view.SystemAdvancedFirewall,
  ),
);
const scrub = page(() =>
  import("./www/firewall_scrub").then((view) => view.FirewallScrub),
);
const scrubEdit = page(() =>
  import("./www/firewall_scrub").then((view) => view.FirewallScrubEdit),
);
const statusWireless = page(() =>
  import("./www/status_wireless").then((view) => view.StatusWireless),
);
const initialSetup = page(() =>
  import("./views/core/initial_setup").then((view) => view.CoreInitialSetup),
);
const cron = page(() =>
  import("./views/cron/index").then((view) => view.CronIndex),
);

const syslog = page(() =>
  import("./views/syslog/index").then((view) => view.SyslogIndex),
);

const tunables = page(() =>
  import("./views/core/tunables").then((view) => view.CoreTunables),
);

const hasync = page(() =>
  import("./views/core/hasync").then((view) => view.CoreHasync),
);
const hasyncStatus = page(() =>
  import("./views/core/hasync_status").then((view) => view.CoreHasyncStatus),
);

const general = page(() =>
  import("./www/system_general").then((view) => view.SystemGeneral),
);
const admin = page(() =>
  import("./www/system_advanced_admin").then(
    (view) => view.SystemAdvancedAdmin,
  ),
);
const opendns = page(() =>
  import("./www/services_opendns").then((view) => view.ServicesOpendns),
);
const ntpd = page(() =>
  import("./www/services_ntpd").then((view) => view.ServicesNtpd),
);
const ntpdGps = page(() =>
  import("./www/services_ntpd_gps").then((view) => view.ServicesNtpdGps),
);
const ntpdPps = page(() =>
  import("./www/services_ntpd_pps").then((view) => view.ServicesNtpdPps),
);
const captivePortal = page(() =>
  import("./views/captiveportal/index").then((view) => view.CaptivePortal),
);
const captivePortalSessions = page(() =>
  import("./views/captiveportal/sessions").then(
    (view) => view.CaptivePortalSessions,
  ),
);
const captivePortalVouchers = page(() =>
  import("./views/captiveportal/vouchers").then(
    (view) => view.CaptivePortalVouchers,
  ),
);
const coreReboot = page(() =>
  import("./views/core/reboot").then((view) => view.CoreReboot),
);
const coreHalt = page(() =>
  import("./views/core/halt").then((view) => view.CoreHalt),
);
const coreDashboard = page(() =>
  import("./views/core/dashboard").then((view) => view.CoreDashboard),
);
const coreLicense = page(() =>
  import("./views/core/license").then((view) => view.CoreLicense),
);
const passwordmg = page(() =>
  import("./www/system_usermanager_passwordmg").then(
    (view) => view.SystemUsermanagerPasswordmg,
  ),
);
const ids = page(() => import("./views/ids/index").then((view) => view.Ids));
const idsPolicy = page(() =>
  import("./views/ids/policy").then((view) => view.IdsPolicy),
);
const monitSettings = page(() =>
  import("./views/monit/settings").then((view) => view.MonitSettings),
);
const monitStatus = page(() =>
  import("./views/monit/status").then((view) => view.MonitStatus),
);
const ntpdStatus = page(() =>
  import("./views/ntpd/status").then((view) => view.NtpdStatus),
);
const misc = page(() =>
  import("./www/system_advanced_misc").then((view) => view.SystemAdvancedMisc),
);
const authservers = page(() =>
  import("./www/system_authservers").then((view) => view.SystemAuthservers),
);
const tester = page(() =>
  import("./www/diag_authentication").then((view) => view.DiagAuthentication),
);
const reporter = page(() =>
  import("./www/crash_reporter").then((view) => view.CrashReporter),
);
const log = page(() =>
  import("./views/diagnostics/log").then((view) => view.DiagnosticsLog),
);

/** The core logs; renderPage() takes any module and scope, these are System's, the
 * Firewall's (General is `firewall`, Plain View `filter`) and OpenVPN's. */
const SYSTEM_LOGS = [
  "audit",
  "boot",
  "configd",
  "dhcrelay",
  "dnsmasq",
  "filter",
  "firewall",
  "gateways",
  "hostwatch",
  "ipsec",
  "kea",
  "lighttpd",
  "monit",
  "ntpd",
  "openvpn",
  "pkg",
  "portalauth",
  "resolver",
  "routing",
  "suricata",
  "system",
  "wireguard",
];

const unboundGeneral = page(() =>
  import("./views/unbound/general").then((view) => view.UnboundGeneral),
);
const unboundOverrides = page(() =>
  import("./views/unbound/overrides").then((view) => view.UnboundOverrides),
);
const unboundAdvanced = page(() =>
  import("./views/unbound/advanced").then((view) => view.UnboundAdvanced),
);
const keaCtrlAgent = page(() =>
  import("./views/kea/ctrl_agent").then((view) => view.KeaCtrlAgent),
);
const keaDdns = page(() =>
  import("./views/kea/ddns").then((view) => view.KeaDdns),
);
const keaDhcp4 = page(() =>
  import("./views/kea/dhcp").then((view) => view.KeaDhcpV4),
);
const keaDhcp6 = page(() =>
  import("./views/kea/dhcp").then((view) => view.KeaDhcpV6),
);
const keaLeases4 = page(() =>
  import("./views/kea/leases").then((view) => view.KeaLeasesV4),
);
const keaLeases6 = page(() =>
  import("./views/kea/leases").then((view) => view.KeaLeasesV6),
);
const dnsmasqSettings = page(() =>
  import("./views/dnsmasq/settings").then((view) => view.DnsmasqSettings),
);
const dnsmasqLeases = page(() =>
  import("./views/dnsmasq/leases").then((view) => view.DnsmasqLeases),
);
const radvdSettings = page(() =>
  import("./views/radvd/settings").then((view) => view.RadvdSettings),
);
const dhcrelayRelay = page(() =>
  import("./views/dhcrelay/relay").then((view) => view.DhcrelayRelay),
);
const unboundAcl = page(() =>
  import("./views/unbound/acl").then((view) => view.UnboundAcl),
);
const unboundDnsbl = page(() =>
  import("./views/unbound/dnsbl").then((view) => view.UnboundDnsbl),
);
const unboundForward = page(() =>
  import("./views/unbound/dot").then((view) => view.UnboundForward),
);
const unboundOverview = page(() =>
  import("./views/unbound/overview").then((view) => view.UnboundOverview),
);
const unboundStats = page(() =>
  import("./views/unbound/stats").then((view) => view.UnboundStats),
);
const unboundDot = page(() =>
  import("./views/unbound/dot").then((view) => view.UnboundDnsOverTls),
);
const firmware = page(() =>
  import("./views/core/firmware").then((view) => view.CoreFirmware),
);
const service = page(() =>
  import("./views/core/service").then((view) => view.CoreService),
);
const snapshots = page(() =>
  import("./views/core/snapshot").then((view) => view.CoreSnapshots),
);
const activity = page(() =>
  import("./views/diagnostics/systemactivity").then(
    (view) => view.DiagnosticsActivity,
  ),
);
const memory = page(() =>
  import("./views/diagnostics/treeview").then((view) => view.DiagnosticsMemory),
);
const health = page(() =>
  import("./views/diagnostics/health").then((view) => view.DiagnosticsHealth),
);
const insight = page(() =>
  import("./views/diagnostics/networkinsight").then(
    (view) => view.DiagnosticsInsight,
  ),
);
const netflow = page(() =>
  import("./views/diagnostics/netflow").then((view) => view.DiagnosticsNetflow),
);
const traffic = page(() =>
  import("./views/diagnostics/traffic").then((view) => view.DiagnosticsTraffic),
);
const routes = page(() =>
  import("./views/diagnostics/routes").then((view) => view.DiagnosticsRoutes),
);

/** Each page by its URL; a key ending in `/*` takes the rest of the path as parameters. */
export const pages: Pages = new Map([
  ["/ui/auth/group", authGroup],
  ["/ui/auth/priv", authPriv],
  ["/ui/auth/user", authUser],
  ["/ui/trust/ca", trustCa],
  ["/ui/trust/cert", trustCert],
  ["/ui/trust/crl", trustCrl],
  ["/ui/trust/settings", trustSettings],
  ["/ui/routing/configuration", routingConfiguration],
  ["/ui/routing/gateway_groups", routingGroups],
  ["/ui/routes", routesIndex],
  ["/ui/interfaces/assignment", interfaceAssignment],
  ["/ui/interfaces/overview", interfaceOverview],
  ["/ui/interfaces/settings", interfaceSettings],
  ["/ui/interfaces/vip", interfaceVip],
  ["/ui/firewall/alias", firewallAlias],
  ["/ui/firewall/alias_util", firewallAliasUtil],
  ["/ui/firewall/alias_util/index", firewallAliasUtil],
  ["/ui/firewall/alias_util/index/*", firewallAliasUtil],
  ["/ui/firewall/category", firewallCategory],
  ["/ui/firewall/group", firewallGroup],
  ["/ui/ipsec/connections", ipsecConnections],
  ["/ui/ipsec/connections/settings", ipsecSettings],
  ["/ui/ipsec/key_pairs", ipsecKeyPairs],
  ["/ui/ipsec/leases", ipsecLeases],
  ["/ui/ipsec/sad", ipsecSad],
  ["/ui/ipsec/sessions", ipsecSessions],
  ["/ui/ipsec/spd", ipsecSpd],
  ["/ui/ipsec/tunnels", ipsecTunnels],
  ["/ui/ipsec/vti", ipsecVti],
  ["/ui/wireguard/general", wireguardGeneral],
  ["/ui/unbound/general", unboundGeneral],
  ["/ui/unbound/overrides", unboundOverrides],
  ["/ui/unbound/advanced", unboundAdvanced],
  ["/ui/unbound/acl", unboundAcl],
  ["/ui/radvd/settings", radvdSettings],
  ["/ui/dnsmasq/settings", dnsmasqSettings],
  ["/ui/dnsmasq/leases", dnsmasqLeases],
  ["/ui/ntpd/status", ntpdStatus],
  ["/ui/monit", monitSettings],
  ["/ui/captiveportal", captivePortal],
  ["/ui/captiveportal/session", captivePortalSessions],
  ["/ui/captiveportal/voucher", captivePortalVouchers],
  ["/ui/core/reboot", coreReboot],
  ["/ui/core/halt", coreHalt],
  ["/ui/core/license", coreLicense],
  ["/ui/core/dashboard", coreDashboard],
  // The signed-in landing page and its old address.
  ["/", coreDashboard],
  ["/index.php", coreDashboard],
  ["/ui/ids", ids],
  ["/ui/ids/policy", idsPolicy],
  ["/ui/monit/status", monitStatus],
  ["/ui/kea/dhcp/ctrl_agent", keaCtrlAgent],
  ["/ui/kea/dhcp/ddns", keaDdns],
  ["/ui/kea/dhcp/v4", keaDhcp4],
  ["/ui/kea/dhcp/v6", keaDhcp6],
  ["/ui/kea/dhcp/leases4", keaLeases4],
  ["/ui/kea/dhcp/leases6", keaLeases6],
  ["/ui/dhcrelay/relay", dhcrelayRelay],
  ["/ui/unbound/dnsbl", unboundDnsbl],
  ["/ui/unbound/dnsbl/index", unboundDnsbl],
  ["/ui/unbound/forward", unboundForward],
  ["/ui/unbound/dot", unboundDot],
  ["/ui/unbound/stats", unboundStats],
  ["/ui/unbound/overview", unboundOverview],
  ["/ui/wireguard/diagnostics", wireguardDiagnostics],
  ["/ui/ipsec/pre_shared_keys", ipsecPreSharedKeys],
  ["/ui/openvpn/client_overwrites", openvpnClientOverwrites],
  ["/ui/openvpn/export", openvpnExport],
  ["/ui/openvpn/instances", openvpnInstances],
  ["/ui/openvpn/status", openvpnStatus],
  ["/ui/firewall/filter", firewallFilter],
  ["/ui/firewall/migration", firewallMigration],
  ["/ui/firewall/source_nat", firewallSourceNat],
  ["/ui/firewall/d_nat", firewallDNat],
  ["/ui/firewall/one_to_one", firewallOneToOne],
  ["/ui/firewall/npt", firewallNpt],
  ["/ui/firewall/alias/index", firewallAlias],
  ["/ui/firewall/alias/index/*", firewallAlias],
  ["/ui/diagnostics/firewall/states", diagnosticsFwStates],
  ["/ui/diagnostics/firewall/pf_top", diagnosticsFwPftop],
  ["/ui/diagnostics/firewall/log", diagnosticsFwLog],
  ["/ui/diagnostics/firewall/stats", diagnosticsFwStats],
  ["/ui/diagnostics/firewall/statistics", diagnosticsFwStatistics],
  ["/ui/trafficshaper", trafficShaper],
  ["/ui/trafficshaper/index", trafficShaper],
  ["/ui/trafficshaper/service/statistics", trafficShaperStatistics],
  ["/ui/diagnostics/interface/vip", diagnosticsVip],
  ["/ui/diagnostics/interface/arp", diagnosticsArp],
  ["/ui/diagnostics/interface/ndp", diagnosticsNdp],
  ["/ui/diagnostics/interface/netstat", diagnosticsNetstat],
  ["/ui/diagnostics/dns_diagnostics", diagnosticsDnsDiagnostics],
  ["/ui/diagnostics/portprobe", diagnosticsPortprobe],
  ["/ui/diagnostics/traceroute", diagnosticsTraceroute],
  ["/ui/diagnostics/ping", diagnosticsPing],
  ["/ui/diagnostics/packet_capture", diagnosticsPacketCapture],
  ["/ui/interfaces/neighbor", interfaceNeighbor],
  ["/ui/hostdiscovery/settings", hostdiscoverySettings],
  ["/ui/interfaces/vlan", interfaceVlan],
  ["/ui/interfaces/lagg", interfaceLagg],
  ["/ui/interfaces/bridge", interfaceBridge],
  ["/ui/interfaces/gif", interfaceGif],
  ["/ui/interfaces/gre", interfaceGre],
  ["/ui/interfaces/loopback", interfaceLoopback],
  ["/ui/interfaces/tap", interfaceTap],
  ["/ui/interfaces/vxlan", interfaceVxlan],
  ["/ui/interfaces/wireless", interfaceWireless],
  ["/ui/core/backup/history", backupHistory],
  ["/ui/core/backup/history/*", backupHistory],
  ["/ui/core/defaults", defaults],
  ["/ui/core/initial_setup", initialSetup],
  ["/ui/cron", cron],
  ["/ui/cron/item/open/*", cron],
  ["/ui/core/firmware", firmware],
  ["/ui/core/hasync", hasync],
  ["/ui/core/hasync_status", hasyncStatus],
  ["/ui/core/service", service],
  ["/ui/core/snapshots", snapshots],
  ["/ui/core/tunables", tunables],
  ["/ui/diagnostics/activity", activity],
  ["/ui/diagnostics/traffic", traffic],
  ["/ui/diagnostics/systemhealth", health],
  ["/ui/diagnostics/netflow", netflow],
  ["/ui/diagnostics/networkinsight", insight],
  ["/ui/diagnostics/interface/routes", routes],
  ["/ui/diagnostics/system/memory", memory],
  ["/ui/syslog", syslog],
  ["/system_general.php", general],
  ["/system_advanced_admin.php", admin],
  ["/system_advanced_misc.php", misc],
  ["/services_opendns.php", opendns],
  ["/system_usermanager_passwordmg.php", passwordmg],
  ["/services_ntpd.php", ntpd],
  ["/services_ntpd_gps.php", ntpdGps],
  ["/services_ntpd_pps.php", ntpdPps],
  ["/system_advanced_firewall.php", advancedFirewall],
  ["/system_authservers.php", authservers],
  ["/diag_authentication.php", tester],
  ["/diag_backup.php", backups],
  ["/interfaces.php", interfacesPage],
  ["/interfaces_ppps.php", ppps],
  ["/interfaces_ppps_edit.php", pppsEdit],
  ["/status_wireless.php", statusWireless],
  ["/crash_reporter.php", reporter],
  ["/firewall_schedule.php", schedules],
  ["/firewall_schedule_edit.php", scheduleEdit],
  ["/firewall_scrub.php", scrub],
  ["/firewall_scrub_edit.php", scrubEdit],
  ...SYSTEM_LOGS.map(
    (scope) => [`/ui/diagnostics/log/core/${scope}`, log] as const,
  ),
]);

/** The page for `pathname`, one trailing `/` ignored; a `/*` page also answers without its
 * parameter, as an action's optional argument does (`/ui/cron/item/open/`). */
export function pageFor(
  pathname: string,
  registry: Pages = pages,
): PageEntry | undefined {
  const path =
    pathname.length > 1 && pathname.endsWith("/")
      ? pathname.slice(0, -1)
      : pathname;
  const exact = registry.get(path);
  if (exact) return exact;
  for (const [key, found] of registry) {
    if (
      key.endsWith("/*") &&
      (path.startsWith(key.slice(0, -1)) || path === key.slice(0, -2))
    )
      return found;
  }
  return undefined;
}

/** Starts the import of `pathname`'s page, if it has one of ours. */
export function preloadPage(pathname: string, registry: Pages = pages): void {
  void pageFor(pathname, registry)?.preload?.();
}
