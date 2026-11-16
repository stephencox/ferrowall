import { useEffect, useState } from "react";
import { ChevronRight, ExternalLink, LogOut } from "lucide-react";
import { iconFor, loadRuntimeMenu, menu, pageByUrl } from "../lib/meta.js";
import { pages } from "../pages.js";
import { resolvePage, toMenuUrl, toRoute } from "../lib/router.js";

const hasPorted = (node) => (node.url ? Boolean(pages[node.url]) || /^https?:/.test(node.url) || node.url.includes("logout") : (node.children ?? []).some(hasPorted));

export function Sidebar({ route, onLogout, onNavigate, portedOnly, setPortedOnly, collapsed }) {
  // Same page resolution as Page.jsx (legacy aliases, hash actions, first tab).
  const url = resolvePage(toMenuUrl(route), (candidate) => pageByUrl.has(candidate) || Boolean(pages[candidate]), [...pageByUrl.keys()]);
  const trail = pageByUrl.get(url)?.trail ?? [];
  const [open, setOpen] = useState(() => new Set(trail.slice(0, -1)));
  const [menuVersion, setMenuVersion] = useState(0);

  // Runtime menu entries (assigned interfaces), refreshed on navigation like PHP's per-page menu.
  useEffect(() => {
    loadRuntimeMenu().then((changed) => changed && setMenuVersion((version) => version + 1));
  }, [url]);

  // Follow navigation: open the branch that holds the current page.
  useEffect(() => {
    setOpen((current) => {
      const next = new Set(trail.length ? [trail[0]] : []);
      for (const name of trail.slice(1, -1)) next.add(`${trail[0]}/${name}`);
      for (const key of current) if (typeof key === "string" && key.includes("/")) next.add(key);
      return next;
    });
    // menuVersion: a page the runtime menu adds (Firewall: NAT: Outbound) opens its branch too.
  }, [url, menuVersion]);

  const toggle = (key, top) =>
    setOpen((current) => {
      const next = new Set(top ? [...current].filter((k) => typeof k === "string" && k.includes("/")) : current);
      current.has(key) ? next.delete(key) : next.add(key);
      return next;
    });

  function leaf(node, depth) {
    if (portedOnly && !hasPorted(node)) return null;
    const external = /^https?:/.test(node.url);
    const logout = node.url.includes("logout");
    const ported = Boolean(pages[node.url]) || external || logout;
    const current = node.url === url;
    const Icon = node.icon ? iconFor(node.icon) : null;
    const props = {
      className: ["leaf", current ? "on" : "", ported ? "" : "unported", `d${depth}`].join(" "),
      title: ported ? node.name : `${node.name}: not ported yet`,
    };
    if (logout) {
      return (
        <button key={node.key} type="button" data-level="configuration" {...props} onClick={onLogout}>
          <LogOut size={15} />
          <span>{node.name}</span>
        </button>
      );
    }
    return (
      <a
        key={node.key}
        data-level="configuration"
        {...props}
        href={external ? node.url : `#${toRoute(node.url)}`}
        target={external ? "_blank" : undefined}
        rel={external ? "noreferrer" : undefined}
        aria-current={current ? "page" : undefined}
        onClick={onNavigate}
      >
        {Icon ? <Icon size={15} /> : null}
        <span>{node.name}</span>
        {external ? <ExternalLink size={12} className="faint" /> : null}
      </a>
    );
  }

  return (
    <nav className={collapsed ? "sidebar collapsed" : "sidebar"} aria-label="Main menu" data-region="menu">
      <a className="brand" href="#/ui/core/dashboard" onClick={onNavigate}>
        <span className="mark" aria-hidden="true">
          <svg viewBox="0 0 24 24" width="22" height="22">
            <path d="M3 5h18v3H6v8h15v3H3z" />
            <path d="M9 10.5h12v3H9z" opacity=".7" />
          </svg>
        </span>
        <span className="word">
          OPN<b>sense</b>
        </span>
      </a>
      <div className="menu">
        {menu.map((top) => {
          if (portedOnly && !hasPorted(top)) return null;
          const Icon = iconFor(top.icon);
          const isOpen = open.has(top.name);
          const active = trail[0] === top.name;
          return (
            <div key={top.key} className={["cat", isOpen ? "open" : "", active ? "active" : "", top.key === "Port" ? "port" : ""].join(" ")}>
              <button type="button" className="cat-head" data-level="category" aria-expanded={isOpen} onClick={() => toggle(top.name, true)} title={top.name}>
                <Icon size={17} />
                <span>{top.name}</span>
                <ChevronRight size={14} className="chev" />
              </button>
              {isOpen ? (
                <div className="cat-body">
                  {(top.children ?? []).map((node) => {
                    if (node.url) return leaf(node, 1);
                    if (portedOnly && !hasPorted(node)) return null;
                    const key = `${top.name}/${node.name}`;
                    const groupOpen = open.has(key);
                    const GroupIcon = node.icon ? iconFor(node.icon) : null;
                    return (
                      <div key={node.key} className={groupOpen ? "group open" : "group"}>
                        <button type="button" className="group-head" data-level="function" aria-expanded={groupOpen} onClick={() => toggle(key)}>
                          {GroupIcon ? <GroupIcon size={15} /> : null}
                          <span>{node.name}</span>
                          <ChevronRight size={13} className="chev" />
                        </button>
                        {groupOpen ? <div className="group-body">{(node.children ?? []).map((child) => leaf(child, 2))}</div> : null}
                      </div>
                    );
                  })}
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
      <label className="sidebar-foot">
        <input type="checkbox" checked={portedOnly} onChange={(event) => setPortedOnly(event.target.checked)} />
        <span>Only show ported pages</span>
      </label>
    </nav>
  );
}
