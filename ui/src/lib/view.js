import { createContext, useContext } from "react";

// Per-page view switches OPNsense has in its page header: advanced mode and
// full help. `focus` is a field id the command palette asked to highlight.
export const ViewContext = createContext({ advanced: false, fullHelp: false, focus: null, setAdvancedCount: () => {} });
export const useView = () => useContext(ViewContext);

// System pages that are still PHP in stock OPNsense have no form XML; these
// are the labels those pages show.
export const legacyLabels = {
  general: {
    hostname: ["Hostname", "Name of the firewall host, without domain part."],
    domain: ["Domain", "Do not use 'local' as a domain name. It will cause local hosts running mDNS (avahi, bonjour, etc.) to be unable to resolve local hosts not running mDNS."],
    timezone: ["Time zone", "Select the location closest to you."],
    language: ["Language", "Choose a language for the web GUI."],
    prefer_ipv4: ["Prefer IPv4 over IPv6", "Prefer IPv4 over IPv6 when resolving hostnames."],
    dnssearchdomain: ["DNS search domain", "Enter an additional domain to add to the local list of search domains."],
    dnsallowoverride: ["Allow DNS server list to be overridden by DHCP/PPP on WAN", "If this option is set, DNS servers assigned by a DHCP/PPP server on WAN will be used for its own purposes."],
    dnsallowoverride_exclude: ["Exclude interfaces", "Exclude interfaces from DNS server list override."],
    dnslocalhost: ["Do not use the local DNS service as a nameserver for this system", "By default localhost (127.0.0.1) will be used as the first nameserver when a local DNS service is enabled."],
    gw_switch_default: ["Gateway switching", "Allow default gateway switching."],
    picture: ["Picture", "Optional image shown in the dashboard system widget."],
  },
};
