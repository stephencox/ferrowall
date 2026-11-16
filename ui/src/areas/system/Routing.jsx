// System: Gateways (configuration.volt, groups.volt) and Routes
// (Routes/index.volt, Diagnostics/routes.volt).
import { useState } from "react";
import { Plug, Trash2 } from "lucide-react";
import { useToast } from "../../components/ui.jsx";
import { postJson } from "../../lib/api.js";
import { ServerGrid, useApi, useConfirm } from "./common.jsx";
import { ModelGrid } from "./ModelUI.jsx";

const plugClass = (label) => (/danger/.test(label) ? "bad" : /warning/.test(label) ? "warn" : /success/.test(label) ? "ok" : "");

export function Gateways() {
  return (
    <ModelGrid
      search="/api/routing/settings/search_gateway"
      get="/api/routing/settings/get_gateway"
      set="/api/routing/settings/set_gateway"
      add="/api/routing/settings/add_gateway"
      del="/api/routing/settings/del_gateway"
      toggle="/api/routing/settings/toggle_gateway"
      recordKey="gateway_item"
      form="Routing/dialogEditGateway"
      noun="gateway"
      apply="/api/routing/settings/reconfigure"
      hashSearch
      hashEdit
      canDelete={(row) => !row.virtual}
      formatters={{
        nameformatter: (row) => <span>{row.name} {row.defaultgw ? <strong>(active)</strong> : null}</span>,
        interfaceformatter: (row) => row.interface_descr,
        protocolformatter: (row) => (row.ipprotocol === "inet" ? "IPv4" : "IPv6"),
        priorityformatter: (row) => <span>{row.defunct ? "defunct" : row.priority}{row.upstream ? <small> (upstream)</small> : null}</span>,
        statusformatter: (row) => <span className={`system-badge ${plugClass(row.label_class)}`} title={row.status}><Plug size={12} /> {row.status}</span>,
        descriptionFormatter: (row) => row.descr,
      }}
    />
  );
}

export function GatewayGroups() {
  return (
    <>
      <ModelGrid
        search="/api/routing/group_settings/search"
        get="/api/routing/group_settings/get"
        set="/api/routing/group_settings/set"
        add="/api/routing/group_settings/add"
        del="/api/routing/group_settings/del"
        recordKey="gateway_group"
        bulk={{ del: true }}
        form="Routing/dialogEditGatewayGroup"
        noun="gateway group"
        apply="/api/routing/group_settings/reconfigure"
        formatters={{
          gateways: (row) => (
            <table className="system-tiers">
              <tbody>
                {Object.entries(row.gateways ?? {}).filter(([, list]) => list.length).map(([tier, list]) => (
                  <tr key={tier}>
                    <th>Tier {tier}</th>
                    <td>
                      {list.map((gw) => (
                        <div key={gw.name} title={`${gw.status_translated} (Loss ${gw.loss ?? "~"} | Delay ${gw.delay ?? "~"} | stddev ${gw.stddev ?? "~"})`}>
                          <span className={`system-badge ${plugClass(gw.label)}`}><Plug size={11} /></span> {gw.name}
                        </div>
                      ))}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          ),
        }}
      />
      <p className="faint small" style={{ padding: "0 4px" }}>
        Remember to use these Gateway Groups in firewall rules in order to enable load balancing, failover, or policy-based routing. Without rules directing
        traffic into the Gateway Groups, they will not be used.
      </p>
    </>
  );
}

export function StaticRoutes() {
  return (
    <ModelGrid
      search="/api/routes/routes/searchroute"
      get="/api/routes/routes/getroute"
      set="/api/routes/routes/setroute"
      add="/api/routes/routes/addroute"
      del="/api/routes/routes/delroute"
      toggle="/api/routes/routes/toggleroute"
      recordKey="route"
      bulk={{ del: true, toggle: true }}
      form="Routes/dialogEditRoute"
      noun="route"
      apply="/api/routes/routes/reconfigure"
    />
  );
}

/** Diagnostics/routes.volt: the kernel routing table, with name resolution and delete. */
export function RouteTable() {
  const [resolve, setResolve] = useState(false);
  const { data, loading, reload } = useApi(`/api/diagnostics/interface/get_routes?resolve=${resolve ? "yes" : ""}`);
  const [ask, dialog] = useConfirm();
  const toast = useToast();
  const rows = Array.isArray(data) ? data : [];
  async function remove(row) {
    if (!(await ask(`Do you really want to delete route ${row.destination} via ${row.gateway}?`, { title: "Delete route" }))) return;
    const response = await postJson("/api/diagnostics/interface/del_route", { destination: row.destination, gateway: row.gateway });
    if (response?.message === "error") toast("The route was not deleted.", "bad");
    reload();
  }
  const columns = [
    { id: "proto", label: "Proto" },
    { id: "destination", label: "Destination", mono: true },
    { id: "gateway", label: "Gateway", mono: true },
    { id: "flags", label: "Flags" },
    { id: "use", label: "Use" },
    { id: "mtu", label: "MTU" },
    { id: "netif", label: "Netif" },
    { id: "intf_description", label: "Netif (name)" },
    { id: "expire", label: "Expire" },
    {
      id: "commands", label: "Action", sortable: false,
      render: (row) => <button type="button" className="icon danger" title="Delete" aria-label="Delete route" onClick={() => remove(row)}><Trash2 size={14} /></button>,
    },
  ];
  return (
    <>
      <LocalGrid
        rows={rows}
        columns={columns}
        loading={loading}
        rowKey="id"
        toolbar={
          <label className="system-check small">
            <input type="checkbox" checked={resolve} onChange={(event) => setResolve(event.target.checked)} title="Enable this to attempt to resolve names when displaying the tables. By enabling name resolution, the query may take longer." /> Name resolution
          </label>
        }
        onRefresh={reload}
      />
      {dialog}
    </>
  );
}

/** A client-side bootgrid (ajax: false) over already loaded rows. */
export function LocalGrid({ rows, columns, loading, rowKey = "id", toolbar, onRefresh, sizes = [50, 100, 200, 500, 1000, -1], initialSize = 50, emptyText = "No results found!" }) {
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState(null);
  const [size, setSize] = useState(initialSize);
  const [page, setPage] = useState(1);
  const [hidden, setHidden] = useState(() => new Set(columns.filter((column) => column.hidden).map((column) => column.id)));
  const needle = query.trim().toLowerCase();
  let list = needle ? rows.filter((row) => Object.values(row).some((value) => String(value ?? "").toLowerCase().includes(needle))) : rows;
  if (sort) {
    list = [...list].sort((a, b) => String(a[sort.id] ?? "").localeCompare(String(b[sort.id] ?? ""), undefined, { numeric: true }) * (sort.dir === "asc" ? 1 : -1));
  }
  const total = list.length;
  const shown = size === -1 ? list : list.slice((page - 1) * size, page * size);
  const pages = size === -1 ? 1 : Math.max(1, Math.ceil(total / size));
  const visible = columns.filter((column) => !hidden.has(column.id));
  return (
    <section className="panel grid">
      <header className="panel-head system-gridhead">
        <div className="grow" />
        <label className="search-box">
          <input value={query} placeholder="Search" aria-label="Search" onChange={(event) => { setQuery(event.target.value); setPage(1); }} />
        </label>
        {toolbar}
        {onRefresh ? <button type="button" className="btn" onClick={onRefresh}>Refresh</button> : null}
        <details className="system-picker">
          <summary className="icon" title="Columns">⋮</summary>
          <div className="system-picker-menu">
            {columns.filter((column) => column.label).map((column) => (
              <label key={column.id}>
                <input type="checkbox" checked={!hidden.has(column.id)} onChange={() => setHidden((now) => { const next = new Set(now); next.has(column.id) ? next.delete(column.id) : next.add(column.id); return next; })} />
                {column.label}
              </label>
            ))}
          </div>
        </details>
      </header>
      <div className={loading ? "table-wrap stale" : "table-wrap"}>
        <table>
          <thead>
            <tr>
              {visible.map((column) => (
                <th key={column.id}>
                  {column.sortable === false ? column.label : (
                    <button type="button" className="sort" onClick={() => setSort((now) => (now?.id !== column.id ? { id: column.id, dir: "asc" } : now.dir === "asc" ? { id: column.id, dir: "desc" } : null))}>
                      {column.label}{sort?.id === column.id ? (sort.dir === "asc" ? " ↑" : " ↓") : ""}
                    </button>
                  )}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {shown.map((row, index) => (
              <tr key={row[rowKey] ?? index}>
                {visible.map((column) => <td key={column.id} className={column.mono ? "mono" : ""}>{column.render ? column.render(row) : String(row[column.id] ?? "")}</td>)}
              </tr>
            ))}
            {!shown.length ? <tr><td colSpan={visible.length} className="empty">{loading ? "Loading…" : emptyText}</td></tr> : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        <div className="grow" />
        <span className="faint small">{total ? `Showing ${(page - 1) * (size === -1 ? total : size) + 1} to ${size === -1 ? total : Math.min(total, page * size)} of ${total} entries` : ""}</span>
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setPage(1); }}>
          {sizes.map((n) => <option key={n} value={n}>{n === -1 ? "All" : n}</option>)}
        </select>
        <button type="button" className="btn small" disabled={page <= 1} onClick={() => setPage(page - 1)}>‹</button>
        <span className="small">{page} / {pages}</span>
        <button type="button" className="btn small" disabled={page >= pages} onClick={() => setPage(page + 1)}>›</button>
      </footer>
    </section>
  );
}
