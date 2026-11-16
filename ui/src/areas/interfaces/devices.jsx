// Interfaces: Assignments, Devices (Bridge, GIF, GRE, LAGG, Loopback, VLAN,
// VXLAN), Neighbors, Virtual IPs: Settings — the 26.7 volt pages as MvcGrid specs.
import { urlHash } from "../../lib/router.js";
import { useEffect, useState } from "react";
import { Plug } from "lucide-react";
import { getJson } from "../../lib/api.js";
import { MvcGrid } from "./MvcGrid.jsx";

const crud = (base) => ({
  search: `${base}/search_item`,
  get: `${base}/get_item`,
  set: `${base}/set_item`,
  add: `${base}/add_item`,
  del: `${base}/del_item`,
  apply: `${base}/reconfigure`,
});

const specs = {
  assignment: {
    ...crud("/api/interfaces/assignment"),
    form: "Interfaces/dialogAssignment",
    key: "interface",
    title: "Assignments",
    noun: "assignment",
    formatters: {
      statusformatter: (column, row) => {
        const css = String(row[column.id] ?? "");
        const tone = css.includes("text-success") ? "up" : css.includes("text-danger") ? "down" : "";
        return <Plug size={15} className={`ifc-plug ${tone}`} aria-label={css} />;
      },
    },
  },
  bridge: { ...crud("/api/interfaces/bridge_settings"), form: "Interfaces/dialogBridge", key: "bridge", title: "Bridge", noun: "bridge" },
  gif: { ...crud("/api/interfaces/gif_settings"), form: "Interfaces/dialogGif", key: "gif", title: "GIF", noun: "GIF" },
  gre: { ...crud("/api/interfaces/gre_settings"), form: "Interfaces/dialogGre", key: "gre", title: "GRE", noun: "GRE" },
  lagg: {
    ...crud("/api/interfaces/lagg_settings"),
    search: "/api/interfaces/lagg_settings/search_item",
    form: "Interfaces/dialogLagg",
    key: "lagg",
    title: "LAGG",
    noun: "LAGG",
    formatters: {
      members: (column, row) => String(row[column.id] ?? "").split(",").map((member, index) => <div key={index}>{member}</div>),
    },
  },
  loopback: {
    ...crud("/api/interfaces/loopback_settings"),
    form: "Interfaces/dialogLoopback",
    key: "loopback",
    title: "Loopback",
    noun: "loopback",
    formatters: { loFormatter: (column, row) => `lo${row[column.id]}` },
  },
  vlan: { ...crud("/api/interfaces/vlan_settings"), form: "Interfaces/dialogVlan", key: "vlan", title: "VLAN", noun: "VLAN" },
  vxlan: {
    ...crud("/api/interfaces/vxlan_settings"),
    form: "Interfaces/dialogVxlan",
    key: "vxlan",
    title: "VXLAN",
    noun: "VXLAN",
    formatters: { vxlanFormatter: (column, row) => `vxlan${row[column.id]}` },
  },
  neighbor: {
    ...crud("/api/interfaces/neighbor_settings"),
    search: "/api/interfaces/neighbor_settings/search_item",
    form: "Interfaces/dialogNeighbor",
    key: "neighbor",
    title: "Static Assignments",
    noun: "neighbor",
    extraColumns: [{ id: "origin", label: "Origin", visible: true, type: "string" }],
    commands: (row) => row.origin === "manual",
  },
};

/** get_if_options, fetched once per page load (gif.volt/gre.volt call it on document ready). */
const ifOptions = new Map();
const loadIfOptions = (base) => {
  if (!ifOptions.has(base)) ifOptions.set(base, getJson(`${base}/get_if_options`).catch(() => null));
  return ifOptions.get(base);
};

/** gif/gre "net_selector": get_if_options turns local-addr into a grouped selector with a manual entry. */
function NetSelector({ base, values, setValues }) {
  const [groups, setGroups] = useState(null);
  useEffect(() => {
    loadIfOptions(base).then(setGroups);
  }, [base]);
  if (!groups?.single) return null;
  const current = values["local-addr"] ?? "";
  const known = Object.entries(groups).flatMap(([, group]) => Object.keys(group.items ?? {}));
  return (
    <select
      aria-label="Local address selector"
      value={known.includes(current) ? current : ""}
      onChange={(event) => setValues((state) => ({ ...state, "local-addr": event.target.value }))}
      style={{ marginTop: 6 }}
    >
      <option value="">{groups.single.label}</option>
      {Object.entries(groups)
        .filter(([key, group]) => key !== "single" && group.items)
        .map(([key, group]) => (
          <optgroup key={key} label={group.title}>
            {Object.entries(group.items).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </optgroup>
        ))}
    </select>
  );
}

for (const name of ["gif", "gre"]) {
  const base = `/api/interfaces/${name}_settings`;
  specs[name].fieldExtras = { "local-addr": (props) => <NetSelector base={base} {...props} /> };
}

export function DeviceGrid({ device }) {
  useEffect(() => {
    if (device === "gif" || device === "gre") {
      const base = `/api/interfaces/${device}_settings`;
      ifOptions.delete(base);
      loadIfOptions(base);
    }
  }, [device]);
  return <MvcGrid spec={specs[device]} />;
}

/** Virtual IPs: Settings — mode filter, CARP column formatter, "Select an unassigned VHID". */
export function VipGrid() {
  const [modes, setModes] = useState([]);
  // vip.volt: initialSearchPhrase: getUrlHash('search').
  const [initialSearch] = useState(() => urlHash("search") || "");
  const spec = {
    initialSearch,
    ...crud("/api/interfaces/vip_settings"),
    form: "Interfaces/dialogVip",
    key: "vip",
    title: "Virtual IPs",
    noun: "virtual IP",
    requestExtra: () => (modes.length ? { mode: modes } : {}),
    toolbar: (
      <label className="ifc-filter">
        Filter type
        <select multiple size={1} aria-label="Filter type" value={modes} onChange={(event) => setModes([...event.target.selectedOptions].map((option) => option.value))}>
          <option value="ipalias">IP Alias</option>
          <option value="carp">CARP</option>
          <option value="proxyarp">Proxy ARP</option>
        </select>
      </label>
    ),
    formatters: {
      modeFormatter: (column, row) => {
        const allowed = (column.mode ?? "").split(/\s+/).filter(Boolean);
        if (allowed.length && !allowed.includes(row.mode ?? "")) return "";
        const value = row[column.id];
        if (column.type === "boolean" && (value === "0" || value === "1")) return value === "1" ? "✓" : "✗";
        return value;
      },
    },
    fieldExtras: {
      vhid: ({ values, setValues }) =>
        values.mode === "carp" ? (
          <button
            type="button"
            className="btn"
            style={{ marginTop: 6 }}
            onClick={async () => {
              const data = await getJson("/api/interfaces/vip_settings/get_unused_vhid");
              if (data?.vhid !== undefined) setValues((state) => ({ ...state, vhid: String(data.vhid) }));
            }}
          >
            Select an unassigned VHID
          </button>
        ) : null,
    },
  };
  return <MvcGrid key={modes.join(",")} spec={spec} />;
}
