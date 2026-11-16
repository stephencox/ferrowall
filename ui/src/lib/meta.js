// OPNsense's own menu and form definitions (generated from core XML by
// scripts/extract-meta.mjs), joined to the ported features.
import meta from "../generated/meta.json";
import { sections } from "../features.js";
import { pages, portMenu } from "../pages.js";
import { mergeInterfaceMenu } from "../areas/interfaces/menu.js";
import {
  Archive, ArrowLeftRight, BadgeCheck, Binoculars, BookOpen, BriefcaseMedical, Building2, Calendar, ChartArea,
  ChartBar, ChartLine, Check, CircleDot, Clock, Cog, Copy, Eye, Filter, Flame, Gauge, Globe, HardDrive, HeartPulse,
  History, KeyRound, Laptop, LifeBuoy, List, ListChecks, Lock, LogOut, Navigation, Network, Pencil, Phone, Plug,
  Power, RefreshCw, RotateCw, Rss, Scale, Send, Server, Settings2, Shield, Signpost, Star, Tags, Target, Ticket,
  Users, Wifi, Wrench,
} from "lucide-react";

const icons = {
  "fa-star": Star, "fa-laptop": Laptop, "fa-area-chart": ChartArea, "fa-server": Server, "fa-sitemap": Network,
  "fa-fire": Flame, "fa-globe": Globe, "fa-cog": Cog, "fa-plug": Plug, "fa-support": LifeBuoy,
  "fa-dashboard": Gauge, "fa-balance-scale": Scale, "fa-key": KeyRound, "fa-sign-out": LogOut,
  "fa-line-chart": ChartLine, "fa-bar-chart": ChartBar, "fa-heartbeat": HeartPulse, "fa-binoculars": Binoculars,
  "fa-rss": Rss, "fa-eye": Eye, "fa-medkit": BriefcaseMedical, "fa-users": Users, "fa-history": History,
  "fa-building-o": Building2, "fa-location-arrow": Navigation, "fa-refresh": RefreshCw, "fa-map-signs": Signpost,
  "fa-cogs": Settings2, "fa-hdd-o": HardDrive, "fa-certificate": BadgeCheck, "fa-pencil": Pencil,
  "fa-archive": Archive, "fa-clone": Copy, "fa-wifi": Wifi, "fa-tasks": ListChecks, "fa-calendar": Calendar,
  "fa-list-alt": List, "fa-tags": Tags, "fa-exchange": ArrowLeftRight, "fa-check": Check, "fa-filter": Filter,
  "fa-lock": Lock, "fa-paper-plane-o": Send, "fa-bullseye": Target, "fa-shield": Shield, "fa-clock-o": Clock,
  "fa-repeat": RotateCw, "fa-power-off": Power, "fa-book": BookOpen, "fa-ticket": Ticket, "fa-phone": Phone,
  port: Wrench,
};

export const iconFor = (name) => icons[name] || CircleDot;

// ---- features ----
export const featureById = new Map();
for (const section of sections) {
  for (const feature of section.features) {
    const id = featureById.has(feature.id) ? `${feature.id}-diag` : feature.id;
    featureById.set(id, { ...feature, section: section.title });
  }
}

// ---- menu ----
const opnMenu = meta.menu.filter((node) => node.key !== "Favorites");
export const menu = [...opnMenu, portMenu];

// Every leaf page with its breadcrumb, in menu order.
export const pageList = [];
(function collect(nodes, trail) {
  for (const node of nodes) {
    const path = [...trail, node.name];
    if (node.url) {
      pageList.push({
        url: node.url,
        title: node.name,
        trail: path,
        external: /^https?:/.test(node.url),
        ported: Boolean(pages[node.url]),
        logout: node.url.startsWith("/index.php?logout"),
      });
    }
    if (node.children) collect(node.children, path);
  }
})(menu, []);

export const pageByUrl = new Map(pageList.map((page) => [page.url, page]));

// Entries the menu system adds at runtime (Interfaces: [LAN] ...); see areas/interfaces/menu.js.
export const loadRuntimeMenu = () => mergeInterfaceMenu({ menu, pageList, pageByUrl, pages });

// Pages that share a base path with a #fragment are OPNsense tabs on one screen.
export function tabsFor(url) {
  const base = url.split("#")[0];
  if (!url.includes("#")) return [];
  return pageList.filter((page) => page.url.startsWith(`${base}#`));
}

export const portedCount = () => pageList.filter((page) => page.ported).length;

// ---- forms ----
export const forms = meta.forms;
const fixtureSet = new Set(meta.fixtures || []);
export const isFixture = (url) => [...fixtureSet].some((item) => url === item || url.startsWith(`${item}/`));

const moduleOf = (url) => (url.split("/")[2] || "").replace(/_/g, "").toLowerCase();

/** Settings form: best form XML whose ids, minus the first segment, are paths in `paths`. */
export function matchSettingsForm(root, section, paths, apiUrl) {
  const pathSet = new Set(paths);
  const module = moduleOf(apiUrl);
  let best = null;
  for (const [name, fields] of Object.entries(forms)) {
    if (name.split("/")[1].startsWith("dialog")) continue;
    // The setup wizard reuses system keys under different forms; only the wizard page may use them.
    if (name.includes("/wizard") && root !== "wizard") continue;
    const ids = fields.filter((field) => field.id);
    if (!ids.length) continue;
    const hits = ids.filter((field) => pathSet.has(field.id.split(".").slice(1).join("."))).length;
    if (!hits) continue;
    const rootMatch = ids[0].id.split(".")[0] === root ? 2 : 0;
    const sectionMatch = section && ids.every((field) => field.id.split(".")[1] === section) ? 2 : 0;
    const moduleMatch = name.split("/")[0].toLowerCase() === module ? 1 : 0;
    const score = hits / ids.length + rootMatch + sectionMatch + moduleMatch + hits / 1000;
    if (hits / ids.length >= 0.5 && (!best || score > best.score)) best = { name, fields, score };
  }
  return best;
}

/** Grid dialog: form XML whose ids are `${recordKey}.<column>` for the row's keys. */
export function matchDialogForm(recordKey, keys, apiUrl) {
  const keySet = new Set(keys);
  const module = moduleOf(apiUrl);
  let best = null;
  for (const [name, fields] of Object.entries(forms)) {
    const ids = fields.filter((field) => field.id);
    if (!ids.length) continue;
    if (!keySet.size) {
      // Empty grid: no row keys yet, so go by record key and module alone.
      const own = ids.every((field) => field.id.split(".")[0] === recordKey) && name.split("/")[0].toLowerCase() === module;
      if (own && name.split("/")[1].startsWith("dialog") && !best) best = { name, fields, score: 1 };
      continue;
    }
    const hits = ids.filter((field) => keySet.has(field.id.split(".").slice(1).join("."))).length;
    if (!hits) continue;
    const prefix = ids.filter((field) => field.id.split(".")[0] === recordKey).length / ids.length;
    const moduleMatch = name.split("/")[0].toLowerCase() === module ? 1.5 : 0;
    const score = hits / ids.length + prefix + moduleMatch;
    if (hits / ids.length >= 0.4 && (!best || score > best.score)) best = { name, fields, score };
  }
  return best;
}

// ---- settings index for the command palette ----
// Each form field reachable from a ported settings page, so "DNSSEC" finds
// Services: Unbound DNS: General and highlights that switch.
let settingsIndex;
export function settingIndex() {
  if (settingsIndex) return settingsIndex;
  settingsIndex = [];
  const used = new Set();
  for (const [url, spec] of Object.entries(pages)) {
    const feature = spec.feature && featureById.get(spec.feature);
    const page = pageByUrl.get(url);
    // The setup wizard stores its answers elsewhere; its form XML does not map onto them.
    if (!feature || !page || feature.id === "wizard") continue;
    for (const part of spec.parts) {
      let form;
      if (part === "form") form = feature.form;
      else if (part.startsWith("forms:")) form = feature.forms?.find((item) => item.title === part.slice(6));
      if (!form) continue;
      for (const [name, fields] of Object.entries(forms)) {
        if (name.split("/")[1].startsWith("dialog") || used.has(name)) continue;
        const ids = fields.filter((field) => field.id);
        const first = ids[0]?.id.split(".") || [];
        if (first[0] !== form.root) continue;
        if (form.section && first[1] !== form.section) continue;
        if (!form.section && feature.forms && ids.some((field) => feature.forms.some((other) => other.section && field.id.split(".")[1] === other.section && other !== form))) continue;
        used.add(name);
        for (const field of ids) {
          settingsIndex.push({ url, page, field: field.id, label: field.label, help: field.help });
        }
      }
    }
  }
  return settingsIndex;
}

const words = {
  descr: "Description", description: "Description", if: "Device", ipaddr: "IP address", ipaddrv6: "IPv6 address",
  subnet: "Subnet", mtu: "MTU", mss: "MSS", vhid: "VHID", uuid: "UUID", gid: "Group ID", uid: "User ID",
  ip: "IP address", mac: "MAC address", ipprotocol: "Version", tunable: "Tunable", sysctl: "Tunable", vlanif: "Device", tag: "Tag", pcp: "Priority",
};
export function humanize(key) {
  const known = words[String(key).toLowerCase()];
  if (known) return known;
  const text = String(key).replace(/[_-]+/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2").trim();
  return text.charAt(0).toUpperCase() + text.slice(1);
}
