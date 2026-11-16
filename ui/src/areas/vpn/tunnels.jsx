// IPsec: Tunnel Settings [legacy] (26.7 OPNsense/IPsec/tunnels.volt, /ui/ipsec/tunnels).
//
// Not in the 26.7 menu; the IPsecOverrideStatus notice and links from older releases
// lead here. Two grids over the legacy <ipsec><phase1>/<phase2> entries
// (/api/ipsec/tunnel/*), phase 2 following the selected phase 1, the legacy
// subsystem's pending-changes notice with Apply, and the "Enable IPsec" switch.
// Add/edit/copy go to vpn_ipsec_phase1.php / vpn_ipsec_phase2.php, which 26.7 no
// longer ships (both answer "Page not found", see LegacyEditorGone).

import { useCallback, useEffect, useRef, useState } from "react";
import {
  ArrowDown, ArrowUp, ChevronLeft, ChevronRight, Columns3, CopyPlus, LoaderCircle, Pencil, Plus, RefreshCw, Search, Trash2,
} from "lucide-react";
import { Switch } from "../../components/ui.jsx";
import { postJson } from "../../lib/api.js";
import { go } from "../../lib/router.js";
import { ServiceControl } from "./mvc.jsx";

// tunnels.volt: the warning names the end-of-maintenance release from `opnsense-version -v`'s
// minor number (26.1 for x.1 and x.7, else 26.4); this build is 26.7.
const PRODUCT_VERSION = "26.7";
const EOL = ["1", "7"].includes(PRODUCT_VERSION.split(".")[1] ?? "1") ? "26.1" : "26.4";

const ROW_COUNTS = [7, 20, 50, 100, 200, 500, -1];

const PHASE1_COLUMNS = [
  { id: "enabled", label: "Enabled", width: "6em", toggle: true, sortable: false },
  { id: "id", label: "ikeid", visible: false },
  { id: "seqid", label: "seqid", visible: false },
  { id: "type", label: "Type", width: "7em" },
  { id: "remote_gateway", label: "Remote Gateway", width: "20em", render: (row) => (row.mobile ? <strong>Mobile Client</strong> : row.remote_gateway) },
  { id: "mode", label: "Mode", width: "10em" },
  { id: "proposal", label: "Phase 1 Proposal", width: "20em" },
  { id: "authentication", label: "Authentication" },
  { id: "description", label: "Description" },
];

const PHASE2_COLUMNS = [
  { id: "enabled", label: "Enabled", width: "6em", toggle: true, sortable: false },
  { id: "id", label: "ID", visible: false },
  { id: "uniqid", label: "uniqid", visible: false },
  { id: "reqid", label: "Reqid", width: "6em" },
  { id: "type", label: "Type", width: "8em", sortable: false, render: (row) => `${row.protocol} ${row.mode}` },
  { id: "local_subnet", label: "Local Subnet", width: "18em" },
  { id: "remote_subnet", label: "Remote Subnet", width: "18em" },
  { id: "proposal", label: "Phase 2 Proposal", width: "20em" },
  { id: "description", label: "Description" },
];

const store = {
  get: (key) => {
    try {
      return sessionStorage.getItem(key);
    } catch {
      return null;
    }
  },
  set: (key, value) => {
    try {
      sessionStorage.setItem(key, String(value));
    } catch {
      // no session storage: the page opens on the first phase 1 again
    }
  },
};

const text = (value) => (value == null || value === false ? "" : typeof value === "object" ? JSON.stringify(value) : String(value));

/**
 * One UIBootgrid of the page: server-side search/sort/paging, the rowtoggle formatter
 * (POST toggle + row id), the delete command (POST del + row id) and the volt's commands.
 */
function TunnelGrid({ heading, scope, search, toggle, del, columns, request, rowCount, selected, onSelect, onLoaded, commands, footer, initialPage = 1, pageRef }) {
  const [data, setData] = useState(null);
  const [phrase, setPhrase] = useState("");
  const [page, setPage] = useState(initialPage);
  const [size, setSize] = useState(rowCount);
  const [sort, setSort] = useState(null);
  const [version, setVersion] = useState(0);
  const [busy, setBusy] = useState(null);
  const [chooser, setChooser] = useState(false);
  const [shown, setShown] = useState(() => new Set(columns.filter((column) => column.visible !== false).map((column) => column.id)));
  const requestKey = JSON.stringify(request ?? {});
  // The page's loaded handler, current without reloading the grid when it changes.
  const loaded = useRef(onLoaded);
  useEffect(() => {
    loaded.current = onLoaded;
  });
  useEffect(() => {
    if (pageRef) pageRef.current = page;
  }, [page, pageRef]);

  useEffect(() => {
    let live = true;
    const body = { current: page, rowCount: size, sort: sort ? { [sort.id]: sort.dir } : {}, searchPhrase: phrase, ...(request ?? {}) };
    postJson(search, body)
      .then((response) => {
        if (!live) return;
        // A remembered page that no longer exists stays on the first page (the volt's click finds no link).
        if (page > 1 && Array.isArray(response?.rows) && !response.rows.length) {
          setPage(1);
          return;
        }
        setData(response);
        loaded.current?.(Array.isArray(response?.rows) ? response.rows : []);
      })
      .catch(() => live && setData({ rows: [], total: 0 }));
    return () => {
      live = false;
    };
  }, [search, page, size, sort, phrase, version, requestKey]);

  const reload = () => setVersion((value) => value + 1);
  const rows = Array.isArray(data?.rows) ? data.rows : [];
  const total = data?.total ?? rows.length;
  const pages = size > 0 ? Math.max(1, Math.ceil(total / size)) : 1;
  const visible = columns.filter((column) => shown.has(column.id));

  async function flip(row) {
    setBusy(row.id);
    await postJson(`${toggle}${row.id}`, {}).catch(() => null);
    setBusy(null);
    reload();
  }

  async function remove(row) {
    if (!window.confirm("Remove selected item(s)?")) return;
    await postJson(`${del}${row.id}`, {}).catch(() => null);
    reload();
  }

  return (
    <section className="panel grid vpn-grid">
      <header className="panel-head">
        <h2 className="vpn-tunnel-heading">{heading}</h2>
        <div className="grow" />
        <label className="search-box">
          <Search size={15} />
          <input value={phrase} placeholder="Search" aria-label={`Search ${heading}`} onChange={(event) => { setPhrase(event.target.value); setPage(1); }} />
        </label>
        <button type="button" className="icon" title="Refresh" aria-label="Refresh" onClick={reload}><RefreshCw size={15} /></button>
        <div className="vpn-chooser">
          <button type="button" className="icon" title="Columns" aria-label="Columns" aria-expanded={chooser} onClick={() => setChooser(!chooser)}><Columns3 size={15} /></button>
          {chooser ? (
            <div className="vpn-chooser-menu" role="menu">
              {columns.map((column) => (
                <label key={column.id}>
                  <input
                    type="checkbox"
                    checked={shown.has(column.id)}
                    onChange={() => setShown((current) => {
                      const next = new Set(current);
                      if (next.has(column.id)) next.delete(column.id);
                      else next.add(column.id);
                      return next;
                    })}
                  />{" "}
                  {column.label}
                </label>
              ))}
            </div>
          ) : null}
        </div>
      </header>
      <div className={data ? "table-wrap" : "table-wrap stale"}>
        <table>
          <thead>
            <tr>
              {onSelect ? <th className="pick" aria-label="Selected" /> : null}
              {visible.map((column) => (
                <th key={column.id} style={column.width ? { width: column.width } : undefined} aria-sort={sort?.id === column.id ? (sort.dir === "asc" ? "ascending" : "descending") : "none"}>
                  {column.sortable === false ? column.label : (
                    <button type="button" className="sort" onClick={() => setSort((current) => (current?.id !== column.id ? { id: column.id, dir: "asc" } : current.dir === "asc" ? { id: column.id, dir: "desc" } : null))}>
                      {column.label}
                      {sort?.id === column.id ? (sort.dir === "asc" ? <ArrowUp size={13} /> : <ArrowDown size={13} />) : null}
                    </button>
                  )}
                </th>
              ))}
              <th className="actions">Commands</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => {
              const picked = onSelect && selected === row.id;
              return (
                <tr
                  key={row.id}
                  className={[row.enabled === "0" ? "off" : "", picked ? "picked" : "", onSelect ? "selectable" : ""].join(" ").trim()}
                  aria-selected={onSelect ? picked : undefined}
                  onClick={onSelect ? () => onSelect(picked ? null : row.id) : undefined}
                >
                  {onSelect ? (
                    <td className="pick" onClick={(event) => event.stopPropagation()}>
                      <input type="radio" name={`${scope}-selected`} aria-label="Select row" checked={Boolean(picked)} onChange={() => onSelect(row.id)} />
                    </td>
                  ) : null}
                  {visible.map((column) => (
                    <td key={column.id}>
                      {column.toggle ? (
                        <span onClick={(event) => event.stopPropagation()}>
                          {busy === row.id ? <LoaderCircle size={15} className="spin" /> : <Switch checked={parseInt(row[column.id], 2) === 1} label={column.label} onChange={() => flip(row)} />}
                        </span>
                      ) : column.render ? column.render(row) : text(row[column.id])}
                    </td>
                  ))}
                  <td className="actions" onClick={(event) => event.stopPropagation()}>
                    {commands(row)}
                    <button type="button" className="icon danger" title="Delete" aria-label="Delete" onClick={() => remove(row)}><Trash2 size={15} /></button>
                  </td>
                </tr>
              );
            })}
            {!rows.length ? (
              <tr>
                <td colSpan={visible.length + 2} className="empty">{data ? "No results found!" : "Loading…"}</td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        {footer}
        <div className="grow" />
        <span className="faint small">{total ? `Showing ${size > 0 ? (page - 1) * size + 1 : 1} to ${size > 0 ? Math.min(total, page * size) : total} of ${total} entries` : "0 entries"}</span>
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setPage(1); }}>
          {ROW_COUNTS.map((n) => <option key={n} value={n}>{n > 0 ? n : "All"}</option>)}
        </select>
        <button type="button" className="icon" aria-label="Previous page" disabled={page <= 1} onClick={() => setPage(page - 1)}><ChevronLeft size={16} /></button>
        <button type="button" className="icon" aria-label="Next page" disabled={page >= pages} onClick={() => setPage(page + 1)}><ChevronRight size={16} /></button>
      </footer>
    </section>
  );
}

export function IpsecTunnels() {
  const [status, setStatus] = useState(null);
  const [pending, setPending] = useState(false);
  const [applying, setApplying] = useState(false);
  const [message, setMessage] = useState("");
  const [selected, setSelected] = useState(null);
  const [service, setService] = useState(0);

  // updateLegacyStatus(): the switch and the pending-changes notice.
  const updateLegacyStatus = useCallback(() => {
    postJson("/api/ipsec/legacy_subsystem/status", {})
      .then((data) => {
        setStatus(data ?? {});
        setPending(false);
        if (data?.isDirty) setMessage("");
      })
      .catch(() => setPending(false));
  }, []);

  // attach_legacy_actions(): before leaving for an editor, remember the phase 1 page and the
  // phase 1 to select on return (the row's ikeid for phase 1 commands, "undefined" for the
  // footer add, else the selected phase 1).
  const phase1Page = useRef(1);
  const [initialPage] = useState(() => {
    const stored = parseInt(store.get("ipsec-tunnels-phase1-page") ?? "", 10);
    return Number.isFinite(stored) && stored > 0 ? stored : 1;
  });
  const remember = (ikeid) => {
    store.set("ipsec-tunnels-phase1-page", phase1Page.current);
    if (ikeid !== null) store.set("ipsec-tunnels-phase1-id", ikeid);
  };

  const phase1Loaded = (rows) => {
    let phase1 = store.get("ipsec-tunnels-phase1-id");
    if (phase1 == null && rows.length > 0) phase1 = rows[0].id;
    if (phase1 != null) {
      const id = parseInt(phase1, 10);
      setSelected(rows.some((row) => row.id === id) ? id : null);
    }
    updateLegacyStatus();
  };

  async function apply() {
    setApplying(true);
    const data = await postJson("/api/ipsec/legacy_subsystem/apply_config", {}).catch(() => null);
    if (data?.message) setMessage(data.message);
    setApplying(false);
    updateLegacyStatus();
    setService((value) => value + 1);
  }

  async function toggleIpsec() {
    if (pending) return;
    setPending(true);
    await postJson("/api/ipsec/tunnel/toggle", {}).catch(() => null);
    updateLegacyStatus();
  }

  const phase1Commands = (row) => (
    <>
      <button type="button" className="icon" title="add phase 2 entry" aria-label="add phase 2 entry" onClick={() => { remember(selected); go(`/vpn_ipsec_phase2.php?ikeid=${row.id}`); }}><Plus size={15} /></button>
      <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => { remember(row.id); go(`/vpn_ipsec_phase1.php?p1index=${row.seqid}`); }}><Pencil size={15} /></button>
      <button type="button" className="icon" title="Clone" aria-label="Clone" onClick={() => { remember(row.id); go(`/vpn_ipsec_phase1.php?dup=${row.seqid}`); }}><CopyPlus size={15} /></button>
    </>
  );
  const phase2Commands = (row) => (
    <>
      <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => { remember(selected); go(`/vpn_ipsec_phase2.php?p2index=${row.uniqid}`); }}><Pencil size={15} /></button>
      <button type="button" className="icon" title="Clone" aria-label="Clone" onClick={() => { remember(selected); go(`/vpn_ipsec_phase2.php?dup=${row.uniqid}`); }}><CopyPlus size={15} /></button>
    </>
  );

  return (
    <>
      <div className="vpn-toolbar">
        <div className="grow" />
        <ServiceControl service="ipsec" refresh={service} />
      </div>
      <div className="notice warn vpn-eol" role="alert">
        <p><strong>{`This component is reaching the end of the line, official maintenance will end as of version ${EOL}`}</strong></p>
      </div>
      {message ? <div className="notice" role="alert"><p>{message}</p></div> : null}
      {status?.isDirty ? (
        <div className="apply-banner" role="alert">
          <span>
            The IPsec tunnel configuration has been changed.<br />
            You must apply the changes in order for them to take effect.
          </span>
          <button type="button" className="btn primary" onClick={apply} disabled={applying}>
            {applying ? <LoaderCircle size={15} className="spin" /> : null}
            Apply changes
          </button>
        </div>
      ) : null}
      <TunnelGrid
        heading="Phase 1"
        scope="phase1"
        search="/api/ipsec/tunnel/search_phase1"
        toggle="/api/ipsec/tunnel/toggle_phase1/"
        del="/api/ipsec/tunnel/del_phase1/"
        columns={PHASE1_COLUMNS}
        rowCount={ROW_COUNTS[0]}
        selected={selected}
        onSelect={(id) => {
          setSelected(id);
          remember(id);
        }}
        onLoaded={phase1Loaded}
        initialPage={initialPage}
        pageRef={phase1Page}
        commands={phase1Commands}
        footer={<button type="button" className="btn primary" title="add phase 1 entry" onClick={() => { remember(undefined); go("/vpn_ipsec_phase1.php"); }}><Plus size={15} /> Add</button>}
      />
      <TunnelGrid
        heading="Phase 2"
        scope="phase2"
        search="/api/ipsec/tunnel/search_phase2"
        toggle="/api/ipsec/tunnel/toggle_phase2/"
        del="/api/ipsec/tunnel/del_phase2/"
        columns={PHASE2_COLUMNS}
        rowCount={ROW_COUNTS[0]}
        request={{ ikeid: selected ?? "__not_found__" }}
        onLoaded={updateLegacyStatus}
        commands={phase2Commands}
      />
      <section className="panel settings">
        <div className="vpn-form-body">
          <label className="inline-switch">
            <Switch checked={status?.enabled === true} disabled={status == null || pending} onChange={toggleIpsec} label="Enable IPsec" />
            <strong>Enable IPsec</strong>
          </label>
        </div>
      </section>
    </>
  );
}

/**
 * vpn_ipsec_phase1.php / vpn_ipsec_phase2.php: removed from core before 26.7 (#8348), so the
 * reference GUI answers both with its "Page not found" page (HTTP 404). The tunnel overview's
 * add, edit and copy buttons still point here.
 */
export function LegacyEditorGone() {
  return (
    <section className="panel">
      <p>
        <a href="#" onClick={(event) => { event.preventDefault(); window.history.back(); }}>Go back to previous page</a>
      </p>
    </section>
  );
}
