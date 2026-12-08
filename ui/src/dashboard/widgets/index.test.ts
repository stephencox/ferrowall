import { expect, test } from "vitest";
import { widgets } from "./index";

test("every widget Core.xml offers is registered by its module file", () => {
  expect(Object.keys(widgets).sort()).toEqual([
    "Announcements.js",
    "Carp.js",
    "Certificates.js",
    "Cpu.js",
    "Disk.js",
    "DnsmasqLeases.js",
    "Firewall.js",
    "FirewallStates.js",
    "Gateways.js",
    "HealthGraph.js",
    "InterfaceStatistics.js",
    "Interfaces.js",
    "IpsecLeases.js",
    "IpsecTunnels.js",
    "KeaLeases.js",
    "LiveLog.js",
    "Mbuf.js",
    "Memory.js",
    "Monit.js",
    "Notes.js",
    "OpenVPNClients.js",
    "OpenVPNServers.js",
    "Picture.js",
    "Services.js",
    "Swap.js",
    "SystemInformation.js",
    "ThermalSensors.js",
    "Traffic.js",
    "Wireguard.js",
  ]);
});
