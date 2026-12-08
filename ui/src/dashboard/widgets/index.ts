// The widgets ferrowall draws, by their module file in www/js/widgets (the metadata's
// `filename`). A module not listed here shows "Failed to load widget" in its frame.
import type { WidgetType } from "../Widget";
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
};
