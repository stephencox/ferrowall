// Interfaces: Settings and Hostwatch (Settings / Discovered Hosts tabs).
import { CircleX } from "lucide-react";
import { MvcForm } from "./MvcForm.jsx";
import { MvcGrid } from "./MvcGrid.jsx";
import { useEffect, useState } from "react";
import { Tabs } from "../firewall/kit.jsx";
import { useRouteParts } from "../../lib/router.js";

/** settings.volt: the global form; Apply saves then sends reconfigure; DUID helper links. */
export function InterfaceSettings() {
  const insert = (setValues, value) => setValues((current) => ({ ...current, dhcp6_duid: value ?? "" }));
  return (
    <MvcForm
      spec={{
        form: "Interfaces/dialogSettings",
        get: "/api/interfaces/settings/get",
        set: "/api/interfaces/settings/set",
        root: "settings",
        title: "Settings",
        apply: "/api/interfaces/settings/reconfigure",
        applySaves: true,
        extras: {
          dhcp6_duid: ({ setValues, data }) => {
            const duids = data?.duids ?? {};
            const link = (id, label) => (
              <a key={id} href="#" onClick={(event) => { event.preventDefault(); insert(setValues, duids[id]); }}>
                {label}
              </a>
            );
            return (
              <div className="ifc-duid-links" style={{ display: "grid", gap: 2, marginTop: 6 }}>
                {link("current", "Insert the currently configured DUID")}
                {link("llt", "Insert a new LLT DUID")}
                {link("ll", "Insert a new LL DUID")}
                {link("uuid", "Insert a new UUID DUID")}
                {link("en", "Insert a new EN DUID")}
                <a href="#" className="danger-text" onClick={(event) => { event.preventDefault(); insert(setValues, ""); }}>
                  <CircleX size={13} /> <small>Clear</small>
                </a>
              </div>
            );
          },
        },
      }}
    />
  );
}

/** Hostdiscovery settings tab: form, service widget, Apply saves then reconfigures. */
export function HostwatchSettings() {
  return (
    <MvcForm
      spec={{
        form: "Hostdiscovery/general",
        get: "/api/hostdiscovery/settings/get",
        set: "/api/hostdiscovery/settings/set",
        root: "hostdiscovery",
        title: "Settings",
        apply: "/api/hostdiscovery/service/reconfigure",
        applySaves: true,
        service: "/api/hostdiscovery/service",
      }}
    />
  );
}

const hostColumns = [
  { id: "interface_name", label: "Interface", visible: true, type: "string" },
  { id: "ip_address", label: "IP Address", visible: true, type: "string" },
  { id: "ether_address", label: "MAC Address", visible: true, type: "string" },
  { id: "organization_name", label: "Organization", visible: true, type: "string" },
  { id: "first_seen", label: "First Seen", visible: false, type: "string" },
  { id: "last_seen", label: "Last Seen", visible: true, type: "string", formatter: "isodatetime" },
];

/** Discovered Hosts tab: read-only grid sorted on last_seen desc by default. */
export function HostwatchHosts() {
  return (
    <MvcGrid
        spec={{
          search: "/api/hostdiscovery/service/search",
          columns: hostColumns,
          title: "Discovered Hosts",
          readOnly: true,
          defaultSort: { last_seen: "desc" },
          rowKey: (row, index) => `${row.ip_address}-${row.ether_address}-${index}`,
        }}
    />
  );
}

/** /ui/hostdiscovery/settings: the Settings and Discovered Hosts tabs (hosts load when opened, as in PHP). */
export function HostwatchPage({ tab: initial = "settings" }) {
  const linked = useRouteParts();
  const fromUrl = linked.fragment === "hosts" ? "hosts" : linked.fragment === "settings" ? "settings" : initial;
  const [tab, setTab] = useState(fromUrl);
  const [opened, setOpened] = useState({ [fromUrl]: true });
  useEffect(() => setTab(fromUrl), [fromUrl]);
  useEffect(() => setOpened((current) => ({ ...current, [tab]: true })), [tab]);
  return (
    <>
      <Tabs tabs={[{ id: "settings", label: "Settings" }, { id: "hosts", label: "Discovered Hosts" }]} active={tab} onChange={setTab} />
      <div hidden={tab !== "settings"}>{opened.settings ? <HostwatchSettings /> : null}</div>
      <div hidden={tab !== "hosts"}>{opened.hosts ? <HostwatchHosts /> : null}</div>
    </>
  );
}
