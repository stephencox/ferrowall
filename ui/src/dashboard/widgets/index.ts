// The widgets ferrowall draws, by their module file in www/js/widgets (the metadata's
// `filename`). A module not listed here shows "Failed to load widget" in its frame.
import type { WidgetType } from "../Widget";
import { HealthGraph } from "./HealthGraph";
import { LiveLog } from "./LiveLog";
import { KeaLeases } from "./KeaLeases";
import { DnsmasqLeases } from "./DnsmasqLeases";
import { OpenVPNServers } from "./OpenVPNServers";
import { OpenVPNClients } from "./OpenVPNClients";
import { Wireguard } from "./Wireguard";
import { IpsecTunnels } from "./IpsecTunnels";
import { IpsecLeases } from "./IpsecLeases";
import { ThermalSensors } from "./ThermalSensors";
import { Monit } from "./Monit";
import { FirewallStates } from "./FirewallStates";
import { Certificates } from "./Certificates";
import { Carp } from "./Carp";
import { Announcements } from "./Announcements";
import { Cpu } from "./Cpu";
import { Disk } from "./Disk";
import { Firewall } from "./Firewall";
import { Gateways } from "./Gateways";
import { Interfaces } from "./Interfaces";
import { InterfaceStatistics } from "./InterfaceStatistics";
import { Mbuf } from "./Mbuf";
import { Memory } from "./Memory";
import { Notes } from "./Notes";
import { Picture } from "./Picture";
import { Services } from "./Services";
import { Swap } from "./Swap";
import { SystemInformation } from "./SystemInformation";
import { Traffic } from "./Traffic";

export const widgets: Record<string, WidgetType> = {
  "SystemInformation.js": SystemInformation,
  "Memory.js": Memory,
  "Disk.js": Disk,
  "Swap.js": Swap,
  "Mbuf.js": Mbuf,
  "Picture.js": Picture,
  "Notes.js": Notes,
  "Interfaces.js": Interfaces,
  "Gateways.js": Gateways,
  "Services.js": Services,
  "Announcements.js": Announcements,
  "InterfaceStatistics.js": InterfaceStatistics,
  "Firewall.js": Firewall,
  "Traffic.js": Traffic,
  "Cpu.js": Cpu,
  "Carp.js": Carp,
  "FirewallStates.js": FirewallStates,
  "ThermalSensors.js": ThermalSensors,
  "Monit.js": Monit,
  "Certificates.js": Certificates,
  "IpsecLeases.js": IpsecLeases,
  "IpsecTunnels.js": IpsecTunnels,
  "Wireguard.js": Wireguard,
  "OpenVPNClients.js": OpenVPNClients,
  "OpenVPNServers.js": OpenVPNServers,
  "DnsmasqLeases.js": DnsmasqLeases,
  "KeaLeases.js": KeaLeases,
  "LiveLog.js": LiveLog,
  "HealthGraph.js": HealthGraph,
};
