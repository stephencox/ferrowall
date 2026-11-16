// The menu entries OPNsense's menu system adds at runtime:
// - under Interfaces (OPNsense\Interfaces\Menu\Menu::collect): "[LAN]" etc. for every
//   assigned interface, interface groups with their members, and "<descr> Status" under
//   Wireless, from /api/interfaces/legacy_interface/menu;
// - under Firewall (OPNsense\Firewall\Menu\Menu::collect): "Migration assistant" and
//   NAT: "Outbound" while legacy rules exist, from /api/firewall/nat_out/menu.
// Both are merged into the generated menu, the page list and the page map.
import { getJson } from "../../lib/api.js";

const ifPage = (ifname) => ({ feature: null, parts: [{ type: "ifcInterface", ifname }] });
const wirelessPage = (ifname) => ({ feature: null, parts: [{ type: "ifcWirelessStatus", ifname }] });
const SOURCES = ["/api/interfaces/legacy_interface/menu", "/api/firewall/nat_out/menu"];

/** Merge the runtime items into `menu` (in place); true when anything changed. */
export async function mergeInterfaceMenu({ menu, pageList, pageByUrl, pages }) {
  const replies = await Promise.all(SOURCES.map((url) => getJson(url).catch(() => null)));
  if (replies.every((reply) => reply === null)) return false;
  const items = replies.flatMap((reply) => reply?.items ?? []);
  const nodeAt = (path) => {
    let node = { children: menu };
    for (const key of path.split(".")) {
      node = (node.children ?? []).find((child) => child.key === key);
      if (!node) return null;
    }
    return node;
  };
  // Drop what an earlier merge added (the list changes when interfaces or legacy rules change).
  const strip = (node) => {
    const before = node.children?.length ?? 0;
    node.children = (node.children ?? []).filter((child) => !child.dynamic);
    let removed = before !== node.children.length;
    for (const child of node.children) removed = strip(child) || removed;
    return removed;
  };
  const tops = [...new Set(["Interfaces", "Firewall", ...items.map((item) => item.parent.split(".")[0])])].map((key) => menu.find((node) => node.key === key)).filter(Boolean);
  let changed = false;
  for (const top of tops) changed = strip(top) || changed;
  for (const item of items) {
    const parent = nodeAt(item.parent);
    if (!parent) continue;
    const node = { key: item.key, name: item.name, order: item.order, dynamic: true, visibility: item.visibility };
    if (item.url) node.url = item.url;
    if (item.icon) node.icon = item.icon;
    parent.children = [...(parent.children ?? []), node];
    changed = true;
    if (item.url?.startsWith("/interfaces.php?if=") && !pages[item.url]) pages[item.url] = ifPage(item.url.split("if=")[1].split("&")[0]);
    if (item.url?.startsWith("/status_wireless.php?if=") && !pages[item.url]) pages[item.url] = wirelessPage(item.url.split("if=")[1].split("&")[0]);
  }
  // The menu system drops containers without a URL or visible children (Firewall: "Rules [legacy]"
  // stays empty unless the legacy rules plugin adds per-interface pages).
  const prune = (node) => {
    const before = node.children?.length ?? 0;
    node.children = (node.children ?? []).filter((child) => {
      prune(child);
      return child.url || (child.children ?? []).length;
    });
    return before !== node.children.length;
  };
  for (const top of tops) changed = prune(top) || changed;
  if (!changed) return false;
  const sort = (node) => {
    if (!node.children) return;
    node.children = node.children.map((child, index) => ({ child, index })).sort((a, b) => (a.child.order ?? 1e9) - (b.child.order ?? 1e9) || a.index - b.index).map(({ child }) => child);
    node.children.forEach(sort);
  };
  tops.forEach(sort);
  // Rebuild the page list and the url index for the whole menu.
  pageList.length = 0;
  (function collect(nodes, trail) {
    for (const node of nodes) {
      const path = [...trail, node.name];
      if (node.url) {
        // A "#..." entry (Firewall: Rules: LAN is /ui/firewall/filter/#interface=lan) opens its base page.
        const base = node.url.split("#")[0].replace(/(.)\/$/, "$1");
        pageList.push({ url: node.url, title: node.name, trail: path, external: /^https?:/.test(node.url), ported: Boolean(pages[node.url] || pages[base]), logout: node.url.startsWith("/index.php?logout"), visibility: node.visibility });
      }
      if (node.children) collect(node.children, path);
    }
  })(menu, []);
  pageByUrl.clear();
  for (const page of pageList) pageByUrl.set(page.url, page);
  return true;
}
