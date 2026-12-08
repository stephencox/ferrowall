import { expect, test } from "vitest";
import { widgets } from "./index";

test("every default-dashboard widget is registered by its module file", () => {
  expect(Object.keys(widgets).sort()).toEqual([
    "Announcements.js",
    "Carp.js",
    "Certificates.js",
    "Cpu.js",
    "Disk.js",
    "Firewall.js",
    "FirewallStates.js",
    "Gateways.js",
    "InterfaceStatistics.js",
    "Interfaces.js",
    "Mbuf.js",
    "Memory.js",
    "Monit.js",
    "Notes.js",
    "Picture.js",
    "Services.js",
    "Swap.js",
    "SystemInformation.js",
    "ThermalSensors.js",
    "Traffic.js",
  ]);
});
