// The widgets ferrowall draws, by their module file in www/js/widgets (the metadata's
// `filename`). A module not listed here shows "Failed to load widget" in its frame.
import type { WidgetType } from "../Widget";
import { Disk } from "./Disk";
import { Mbuf } from "./Mbuf";
import { Memory } from "./Memory";
import { Notes } from "./Notes";
import { Picture } from "./Picture";
import { Swap } from "./Swap";
import { SystemInformation } from "./SystemInformation";

export const widgets: Record<string, WidgetType> = {
  "SystemInformation.js": SystemInformation,
  "Memory.js": Memory,
  "Disk.js": Disk,
  "Swap.js": Swap,
  "Mbuf.js": Mbuf,
  "Picture.js": Picture,
  "Notes.js": Notes,
};
