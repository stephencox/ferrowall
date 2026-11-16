// Which ported feature (features.js) answers each OPNsense menu URL, and which
// pieces of it the page shows. A URL that is not listed here renders the
// "not ported yet" page, so the menu is always the full OPNsense menu.
//
// Part syntax:
//   "form"            feature.form
//   "forms:Title"     one entry of feature.forms
//   "records"         feature.records grid
//   "more:noun"       one entry of feature.more
//   "reads:<suffix>"  the feature.reads entries whose url ends with suffix ("reads" = all)
//   any other word    a page component with that name (cron, dashboard, power, keys, ...)

import { areaPages } from "./areas/index.js";

const basePages = {
  // Lobby
  "/ui/core/dashboard": { feature: "dashboard", parts: ["dashboard"] },
  "/ui/core/license": { feature: "license", parts: ["reads"] },
  "/system_usermanager_passwordmg.php": { feature: "password", parts: ["password"] },

  // Reporting
  "/ui/diagnostics/traffic": { feature: "traffic", parts: ["traffic"] },
  "/ui/unbound/overview": { feature: "unbound-report", parts: ["reads"] },
  "/ui/diagnostics/systemhealth": { feature: "health", parts: ["health"] },
  "/ui/diagnostics/networkinsight": { feature: "netflow", parts: ["reads:get_metadata"] },
  "/ui/diagnostics/netflow": { feature: "netflow", parts: ["reads:status"] },

  // System
  "/ui/diagnostics/log/core/audit": { feature: "logs", parts: ["reads:/audit"] },
  "/ui/diagnostics/log/core/configd": { feature: "logs", parts: ["reads:/configd"] },
  "/ui/diagnostics/log/core/boot": { feature: "logs", parts: ["reads:/boot"] },
  "/ui/diagnostics/log/core/system": { feature: "logs", parts: ["reads:/system"] },
  "/ui/diagnostics/log/core/lighttpd": { feature: "logs", parts: ["reads:/lighttpd"] },
  "/ui/core/service": { feature: "services", parts: ["reads"] },
  "/ui/diagnostics/activity": { feature: "activity", parts: ["reads"] },
  "/ui/diagnostics/system/memory": { feature: "health", parts: ["reads:memory", "reads:system_information"] },
  "/ui/auth/user": { feature: "users", parts: ["records", "keys"] },
  "/ui/auth/group": { feature: "groups", parts: ["records"] },
  "/system_authservers.php": { feature: "auth-servers", parts: ["records"] },
  "/diag_backup.php": { feature: "backups", parts: ["reads"] },
  "/ui/core/defaults": { feature: "defaults", parts: ["reads"] },
  "/ui/core/initial_setup": { feature: "wizard", parts: ["form"] },
  "/ui/core/firmware#status": { feature: "firmware", parts: ["reads:/status"] },
  "/ui/core/firmware#settings": { feature: "firmware", parts: ["form"] },
  "/ui/core/firmware#changelog": { feature: "firmware", parts: ["reads:24.7"] },
  "/ui/core/firmware#plugins": { feature: "firmware", parts: ["reads:/plugins"] },
  "/ui/core/firmware#packages": { feature: "firmware", parts: ["reads:/packages"] },
  "/crash_reporter.php": { feature: "firmware", parts: ["reads:crash_reporter/search"] },
  "/ui/routing/configuration": { feature: "gateways", parts: ["records"] },
  "/ui/routing/gateway_groups": { feature: "gateways", parts: ["more:gateway group"] },
  "/ui/routes": { feature: "gateways", parts: ["more:static route"] },
  "/ui/diagnostics/interface/routes": { feature: "neighbors-diag", parts: ["reads:get_routes"] },
  "/ui/core/hasync": { feature: "ha", parts: ["form"] },
  "/ui/core/hasync_status": { feature: "ha", parts: ["reads"] },
  "/system_advanced_admin.php": { feature: "admin", parts: ["form"] },
  "/system_general.php": { feature: "general", parts: ["form"] },
  "/system_advanced_misc.php": { feature: "misc", parts: ["form"] },
  "/ui/core/tunables": { feature: "tunables", parts: ["records"] },
  "/ui/cron": { feature: "cron", parts: ["cron"] },
  "/ui/syslog": { feature: "syslog", parts: ["records"] },
  "/ui/core/snapshots": { feature: "snapshots", parts: ["records"] },
  "/ui/trust/ca": { feature: "trust", parts: ["more:authority"] },
  "/ui/trust/cert": { feature: "trust", parts: ["records"] },
  "/ui/trust/crl": { feature: "trust", parts: ["crl"] },
  "/ui/trust/settings": { feature: "trust", parts: ["form"] },

  // Interfaces
  "/ui/interfaces/assignment": { feature: "assignments", parts: ["records"] },
  "/ui/interfaces/overview": { feature: "assignments", parts: ["reads"] },
  "/ui/interfaces/bridge": { feature: "devices", parts: ["more:bridge"] },
  "/ui/interfaces/gif": { feature: "devices", parts: ["records"] },
  "/ui/interfaces/gre": { feature: "devices", parts: ["more:GRE"] },
  "/ui/interfaces/lagg": { feature: "devices", parts: ["more:LAGG"] },
  "/ui/interfaces/loopback": { feature: "devices", parts: ["more:loopback"] },
  "/interfaces_ppps.php": { feature: "ppp", parts: ["records"] },
  "/ui/interfaces/tap": { feature: "devices", parts: ["more:TAP"] },
  "/ui/interfaces/vlan": { feature: "vlans", parts: ["records"] },
  "/ui/interfaces/vxlan": { feature: "devices", parts: ["more:VXLAN"] },
  "/ui/interfaces/wireless": { feature: "devices", parts: ["more:wireless"] },
  "/ui/hostdiscovery/settings#settings": { feature: "hostwatch", parts: ["form"] },
  "/ui/hostdiscovery/settings#hosts": { feature: "hostwatch", parts: ["reads"] },
  "/ui/interfaces/neighbor": { feature: "neighbors", parts: ["records"] },
  "/ui/interfaces/settings": { feature: "if-settings", parts: ["form", "dhcp"] },
  "/ui/interfaces/vip": { feature: "vips", parts: ["records"] },
  "/ui/diagnostics/interface/vip": { feature: "vips", parts: ["reads"] },
  "/ui/diagnostics/interface/arp": { feature: "neighbors-diag", parts: ["reads:get_arp"] },
  "/ui/diagnostics/interface/ndp": { feature: "neighbors-diag", parts: ["reads:get_ndp"] },
  "/ui/diagnostics/interface/netstat": { feature: "neighbors-diag", parts: ["reads:get_socket_statistics"] },
  "/ui/diagnostics/packet_capture": { feature: "capture", parts: ["reads"] },
  "/ui/diagnostics/ping": { feature: "probes", parts: ["probes:Ping", "reads"] },
  "/ui/diagnostics/dns_diagnostics": { feature: "probes", parts: ["probes:DNS lookup"] },
  "/ui/diagnostics/portprobe": { feature: "probes", parts: ["probes:Port probe"] },
  "/ui/diagnostics/traceroute": { feature: "probes", parts: ["probes:Traceroute"] },

  // Firewall
  "/ui/firewall/settings": { feature: "fw-settings", parts: ["form"] },
  "/firewall_schedule.php": { feature: "schedules", parts: ["records"] },
  "/ui/diagnostics/log/core/firewall": { feature: "firewall-log", parts: ["reads:/log"] },
  "/ui/diagnostics/firewall/log": { feature: "firewall-log", parts: ["reads:/log"] },
  "/ui/diagnostics/firewall/stats": { feature: "firewall-log", parts: ["fwstats"] },
  "/ui/firewall/alias_util/": { feature: "states", parts: ["reads:alias_util/aliases"] },
  "/ui/diagnostics/firewall/states": { feature: "states", parts: ["reads:query_states", "apply"] },
  "/ui/diagnostics/firewall/pf_top": { feature: "states", parts: ["reads:query_pf_top"] },
  "/ui/diagnostics/firewall/statistics": { feature: "states", parts: ["reads:pf_statistics/info"] },
  "/ui/firewall/alias": { feature: "aliases", parts: ["records"] },
  "/ui/firewall/category": { feature: "categories", parts: ["records"] },
  "/ui/firewall/group": { feature: "categories", parts: ["more:interface group"] },
  "/ui/firewall/source_nat": { feature: "nat", parts: ["records"] },
  "/ui/firewall/d_nat": { feature: "nat", parts: ["more:destination NAT rule"] },
  "/ui/firewall/one_to_one": { feature: "nat", parts: ["more:one-to-one rule"] },
  "/ui/firewall/npt": { feature: "nat", parts: ["more:NPTv6 rule"] },
  "/ui/firewall/filter": { feature: "rules", parts: ["records"] },
  "/ui/trafficshaper#pipes": { feature: "shaper", parts: ["records"] },
  "/ui/trafficshaper#queues": { feature: "shaper", parts: ["more:queue"] },
  "/ui/trafficshaper#rules": { feature: "shaper", parts: ["more:shaper rule"] },
  "/ui/trafficshaper/service/statistics": { feature: "shaper", parts: ["reads"] },

  // VPN
  "/ui/openvpn/instances": { feature: "openvpn", parts: ["records", "more:static key"] },
  "/ui/openvpn/client_overwrites": { feature: "openvpn", parts: ["more:override"] },
  "/ui/openvpn/export": { feature: "openvpn", parts: ["reads:export/providers"] },
  "/ui/openvpn/status": { feature: "openvpn", parts: ["reads:search_sessions"] },
  "/ui/ipsec/connections": { feature: "ipsec", parts: ["records"] },
  "/ui/ipsec/pre_shared_keys": { feature: "ipsec", parts: ["more:pre-shared key"] },
  "/ui/ipsec/key_pairs": { feature: "ipsec", parts: ["more:key pair"] },
  "/ui/ipsec/connections/settings": { feature: "ipsec", parts: ["form"] },
  "/ui/ipsec/sessions": { feature: "ipsec", parts: ["reads:search_phase1"] },
  "/ui/ipsec/leases": { feature: "ipsec", parts: ["reads:leases/search"] },
  "/ui/ipsec/sad": { feature: "ipsec", parts: ["reads:sad/search"] },
  "/ui/ipsec/spd": { feature: "ipsec", parts: ["reads:spd/search"] },
  "/ui/ipsec/vti": { feature: "ipsec", parts: ["more:virtual tunnel"] },
  "/ui/wireguard/general#instances": { feature: "wireguard", parts: ["records"] },
  "/ui/wireguard/general#peers": { feature: "wireguard", parts: ["more:peer"] },
  "/ui/wireguard/general#configbuilder": { feature: "wireguard", parts: ["builder"] },

  // Services
  "/ui/captiveportal": { feature: "other-services", parts: ["records"] },
  "/ui/captiveportal/session": { feature: "other-services", parts: ["reads"] },
  "/ui/captiveportal/voucher": { feature: "other-services", parts: ["vouchers"] },
  "/services_opendns.php": { feature: "opendns", parts: ["form"] },
  "/ui/dhcrelay/relay": { feature: "dhcrelay", parts: ["records", "more:destination"] },
  "/ui/dnsmasq/settings#general": { feature: "dnsmasq", parts: ["form"] },
  "/ui/dnsmasq/settings#domains": { feature: "dnsmasq", parts: ["more:domain"] },
  "/ui/dnsmasq/settings#hosts": { feature: "dnsmasq", parts: ["records"] },
  "/ui/dnsmasq/settings#dhcpranges": { feature: "dnsmasq", parts: ["more:range"] },
  "/ui/dnsmasq/settings#dhcpoptions": { feature: "dnsmasq", parts: ["more:option"] },
  "/ui/dnsmasq/settings#dhcpboot": { feature: "dnsmasq", parts: ["more:boot"] },
  "/ui/dnsmasq/settings#dhcptags": { feature: "dnsmasq", parts: ["more:tag"] },
  "/ui/dnsmasq/leases": { feature: "dnsmasq", parts: ["reads"] },
  "/ui/ids": { feature: "ids", parts: ["form", "reads"] },
  "/ui/ids/policy": { feature: "ids", parts: ["records"] },
  "/ui/kea/dhcp/ddns": { feature: "kea", parts: ["form"] },
  "/ui/kea/dhcp/v4": { feature: "kea", parts: ["records"] },
  "/ui/kea/dhcp/v6": { feature: "kea", parts: ["more:DHCPv6 subnet"] },
  "/ui/kea/dhcp/leases4": { feature: "kea", parts: ["reads:leases4/search"] },
  "/ui/kea/dhcp/leases6": { feature: "kea", parts: ["reads:leases6/search"] },
  "/ui/monit": { feature: "monit", parts: ["form", "records", "more:service", "more:test"] },
  "/ui/monit/status": { feature: "monit", parts: ["reads"] },
  "/services_ntpd.php": { feature: "ntp", parts: ["forms:General"] },
  "/services_ntpd_gps.php": { feature: "ntp", parts: ["forms:GPS"] },
  "/services_ntpd_pps.php": { feature: "ntp", parts: ["forms:PPS"] },
  "/ui/ntpd/status": { feature: "ntp", parts: ["reads"] },
  "/ui/radvd/settings": { feature: "radvd", parts: ["records"] },
  "/ui/unbound/general": { feature: "unbound", parts: ["forms:General"] },
  "/ui/unbound/overrides": { feature: "unbound", parts: ["records"] },
  "/ui/unbound/advanced": { feature: "unbound", parts: ["forms:Advanced"] },
  "/ui/unbound/acl": { feature: "unbound", parts: ["more:access list"] },
  "/ui/unbound/dnsbl/index": { feature: "unbound", parts: ["more:blocklist"] },
  "/ui/unbound/forward": { feature: "unbound", parts: ["more:forwarder"] },
  "/ui/unbound/dot": { feature: "unbound", parts: ["more:DNS over TLS"] },
  "/ui/unbound/stats": { feature: "unbound-report", parts: ["reads"] },

  // Power
  "/ui/core/reboot": { feature: "power", parts: ["power"] },
  "/ui/core/halt": { feature: "power", parts: ["power"] },

  // Not in the OPNsense menu: the port's own pages.
  "/port/status": { feature: null, parts: ["portstatus"] },
  "/port/model": { feature: "model", parts: ["samples"] },
};

export const pages = { ...basePages, ...areaPages };

// The port's own menu section, appended after OPNsense's Help.
export const portMenu = {
  key: "Port",
  name: "Port",
  icon: "port",
  children: [
    { key: "Status", name: "Coverage", url: "/port/status" },
    { key: "Model", name: "Model engine", url: "/port/model" },
  ],
};
