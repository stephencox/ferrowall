// Firewall: Diagnostics: States (fw_states.volt), Sessions (fw_pftop.volt)
// and Statistics (treeview.volt fed by pf_statistics/<section>).
import { routeParts } from "../../lib/router.js";
import { useEffect, useMemo, useState, useTransition } from "react";
import { ArrowLeft, ArrowRight, ChevronRight, LoaderCircle, RefreshCw, Search, Trash2, X } from "lucide-react";
import { Modal, useToast } from "../../components/ui.jsx";
import { getJson, postJson } from "../../lib/api.js";
import { BootGrid, Tabs } from "./kit.jsx";
import "./diag.css";

/** `address` formatter: addr:port, IPv6 as addr:[port] (as the volt does). */
const address = (row, side) => {
  const addr = row[`${side}_addr`];
  if (!addr) return "";
  return addr.includes(":") ? `${addr}:[${row[`${side}_port`]}]` : `${addr}:${row[`${side}_port`]}`;
};

const Direction = ({ value }) =>
  value === "out" ? <ArrowLeft size={15} aria-label="out" className="fw-diag-dir" /> : <ArrowRight size={15} aria-label="in" className="fw-diag-dir" />;

/** Rule column: PHP links to /firewall_rule_lookup.php?rid=<label> (opens the rule's page in a new tab). */
const Rule = ({ row, field }) =>
  row.label ? (
    <a className="fw-diag-rule" target="_blank" rel="noreferrer" title={`rid ${row.label}`} href={`/firewall_rule_lookup.php?rid=${encodeURIComponent(row.label)}`}>
      {row[field]}
    </a>
  ) : (
    row[field] ?? ""
  );

function bytes(value) {
  const n = Number(value);
  if (!Number.isFinite(n)) return value ?? "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let index = 0;
  let size = n;
  while (size >= 1024 && index < units.length - 1) {
    size /= 1024;
    index += 1;
  }
  return index ? `${size.toFixed(2)} ${units[index]}` : `${n} B`;
}

/** The "Select rule" picker: GET list_rule_ids, items [{id, descr}]. */
function useRuleIds() {
  const [items, setItems] = useState([]);
  useEffect(() => {
    let live = true;
    getJson("/api/diagnostics/firewall/list_rule_ids")
      .then((data) => live && setItems(Array.isArray(data?.items) ? data.items : []))
      .catch(() => live && setItems([]));
    return () => {
      live = false;
    };
  }, []);
  return items;
}

function RulePicker({ items, value, onChange }) {
  return (
    <select aria-label="Select rule" value={value} onChange={(event) => onChange(event.target.value)} className="fw-diag-rulepick">
      <option value="">Select rule</option>
      {items.map((item) => (
        <option key={item.id} value={item.id}>
          {item.descr}
        </option>
      ))}
    </select>
  );
}

function SearchInput({ value, onChange }) {
  return (
    <label className="search-box">
      <Search size={15} />
      <input value={value} placeholder="Search" aria-label="Search" onChange={(event) => onChange(event.target.value)} />
    </label>
  );
}

function useDebounced(value, delay = 300) {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const id = setTimeout(() => setDebounced(value), delay);
    return () => clearTimeout(id);
  }, [value, delay]);
  return debounced;
}

function Confirm({ title, children, confirmLabel, onConfirm, onClose, danger = true }) {
  const [pending, start] = useTransition();
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>
            {danger ? "No" : "Close"}
          </button>
          <button type="button" className="btn danger" disabled={pending} onClick={() => start(async () => { await onConfirm(); onClose(); })}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} {confirmLabel}
          </button>
        </>
      }
    >
      <div className="fw-diag-confirm">{children}</div>
    </Modal>
  );
}

// ---------- States ----------

const stateColumns = [
  { id: "interface", label: "Int", width: 90 },
  { id: "direction", label: "Dir", formatter: "direction", width: 50 },
  { id: "proto", label: "Proto", width: 80 },
  { id: "src", label: "Source", formatter: "address", sortable: false },
  { id: "nat", label: "Nat", formatter: "address", sortable: false },
  { id: "dst", label: "Destination", formatter: "address", sortable: false },
  { id: "gateway", label: "Gateway", sortable: false },
  { id: "state", label: "State" },
  { id: "descr", label: "Rule", formatter: "rule" },
];

const MSG_STATETABLE = [
  "Resetting the state tables will remove all entries from the corresponding tables. This means that all open connections will be broken and will have to be re-established. This may be necessary after making substantial changes to the firewall and/or NAT rules, especially if there are IP protocol mappings (e.g. for PPTP or IPv6) with open connections.",
  "The firewall will normally leave the state tables intact when changing rules.",
  'Note: If you reset the firewall state table, the browser session may appear to be hung after clicking "Reset". Simply refresh the page to continue.',
];
const MSG_SOURCES = [
  'Resetting the source tracking table will remove all source/destination associations. This means that the "sticky" source/destination association will be cleared for all clients.',
  "This does not clear active connection states, only source tracking.",
];

export function FirewallStates() {
  const toast = useToast();
  const rules = useRuleIds();
  const [tab, setTab] = useState("states");
  // fw_states.volt / fw_pftop.volt: `init_state = window.location.hash.substr(1)` selects that rule.
  const [ruleid, setRuleid] = useState(() => routeParts().fragment);
  const [phrase, setPhrase] = useState("");
  const search = useDebounced(phrase);
  const [reloadKey, setReloadKey] = useState(0);
  const [confirm, setConfirm] = useState(null);
  const params = useMemo(() => ({ searchPhrase: search, ...(ruleid ? { ruleid } : {}) }), [search, ruleid]);

  const drop = (row) =>
    setConfirm({
      title: "Drop state",
      body: <p>Do you really want to drop this state?</p>,
      label: "Yes",
      run: async () => {
        await postJson(`/api/diagnostics/firewall/del_state/${row.id}`);
        setReloadKey((k) => k + 1);
      },
    });

  const killFiltered = () =>
    setConfirm({
      title: "Delete all filtered states",
      body: <p>Are you sure you do want to kill all states matching the provided search criteria?</p>,
      label: "Yes",
      run: async () => {
        const body = { filter: phrase, ...(ruleid ? { ruleid } : {}) };
        const data = await postJson("/api/diagnostics/firewall/kill_states/", body);
        if (data?.result === "ok") toast(`Dropped ${data.dropped_states ?? 0} states.`);
        else toast("No states were killed.", "bad");
        setReloadKey((k) => k + 1);
      },
    });

  const reset = (url, title, lines) =>
    setConfirm({
      title,
      body: lines.map((line) => <p key={line}>{line}</p>),
      label: "Reset",
      neutral: true,
      run: async () => {
        await postJson(url);
        toast(`${title}: done.`);
      },
    });

  return (
    <>
      <Tabs tabs={[{ id: "states", label: "States" }, { id: "actions", label: "Actions" }]} active={tab} onChange={setTab} />
      {tab === "states" ? (
        <BootGrid
          api={{ search: "/api/diagnostics/firewall/query_states", del: "/api/diagnostics/firewall/del_state" }}
          columns={stateColumns}
          params={params}
          noAdd
          noDelete
          rowId="id"
          deleteEach
          searchable={false}
          reloadKey={reloadKey}
          rowCount={50}
          toolbar={
            <div className="fw-toolbar">
              <RulePicker items={rules} value={ruleid} onChange={setRuleid} />
              {phrase || ruleid ? (
                <button type="button" className="btn danger" title="kill all matched states" aria-label="kill all matched states" onClick={killFiltered}>
                  <X size={15} />
                </button>
              ) : null}
              <SearchInput value={phrase} onChange={setPhrase} />
            </div>
          }
          formatters={{
            direction: (value) => <Direction value={value} />,
            address: (_value, row, col) => address(row, col.id),
            rule: (_value, row, col) => <Rule row={row} field={col.id} />,
          }}
          commands={[{ title: "Drop", icon: Trash2, danger: true, onClick: drop }]}
        />
      ) : (
        <section className="panel">
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th>Action</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td>
                    <button type="button" className="btn primary" onClick={() => reset("/api/diagnostics/firewall/flush_states/", "Reset state table", MSG_STATETABLE)}>
                      <Trash2 size={15} /> Reset state table
                    </button>
                  </td>
                </tr>
                <tr>
                  <td>
                    <button type="button" className="btn primary" onClick={() => reset("/api/diagnostics/firewall/flush_sources/", "Reset source tracking", MSG_SOURCES)}>
                      <Trash2 size={15} /> Reset source tracking
                    </button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>
      )}
      {confirm ? (
        <Confirm title={confirm.title} confirmLabel={confirm.label} danger={!confirm.neutral} onConfirm={confirm.run} onClose={() => setConfirm(null)}>
          {confirm.body}
        </Confirm>
      ) : null}
    </>
  );
}

// ---------- Sessions (pfTop) ----------

const topColumns = [
  { id: "dir", label: "Dir", formatter: "direction", width: 50 },
  { id: "proto", label: "Proto", width: 80 },
  { id: "src", label: "Source", formatter: "address", sortable: false },
  { id: "gw", label: "Gateway", formatter: "address", sortable: false },
  { id: "dst", label: "Destination", formatter: "address", sortable: false },
  { id: "state", label: "State" },
  { id: "age", label: "Age (sec)" },
  { id: "expire", label: "Expires (sec)" },
  { id: "pkts", label: "Pkts" },
  { id: "bytes", label: "Bytes", formatter: "bytes" },
  { id: "avg", label: "Avg", visible: false },
  { id: "descr", label: "Rule", formatter: "rule" },
];

export function FirewallSessions() {
  const rules = useRuleIds();
  // fw_states.volt / fw_pftop.volt: `init_state = window.location.hash.substr(1)` selects that rule.
  const [ruleid, setRuleid] = useState(() => routeParts().fragment);
  return (
    <BootGrid
      api={{ search: "/api/diagnostics/firewall/query_pf_top" }}
      columns={topColumns}
      params={ruleid ? { ruleid } : {}}
      readOnly
      rowCount={50}
      toolbar={<RulePicker items={rules} value={ruleid} onChange={setRuleid} />}
      formatters={{
        direction: (value) => <Direction value={value} />,
        address: (_value, row, col) => address(row, col.id),
        rule: (_value, row, col) => <Rule row={row} field={col.id} />,
        bytes: (value) => bytes(value),
      }}
    />
  );
}

// ---------- Statistics (tree view) ----------

const statisticTabs = [
  { id: "info", label: "info" },
  { id: "memory", label: "memory" },
  { id: "timeouts", label: "timeouts" },
  { id: "interfaces", label: "interfaces" },
  { id: "rules", label: "rules" },
];

function matches(key, value, needle) {
  if (!needle) return true;
  if (String(key).toLowerCase().includes(needle)) return true;
  if (value !== null && typeof value === "object") return Object.entries(value).some(([k, v]) => matches(k, v, needle));
  return String(value ?? "").toLowerCase().includes(needle);
}

function TreeNode({ name, value, needle, depth }) {
  const [open, setOpen] = useState(depth < 1);
  if (!matches(name, value, needle)) return null;
  if (value !== null && typeof value === "object") {
    const entries = Object.entries(value);
    const expanded = open || Boolean(needle);
    return (
      <li>
        <button type="button" className="fw-diag-node" aria-expanded={expanded} onClick={() => setOpen(!open)}>
          <ChevronRight size={14} className={expanded ? "fw-diag-open" : ""} /> {name}
        </button>
        {expanded ? (
          <ul>
            {entries.map(([key, child]) => (
              <TreeNode key={key} name={key} value={child} needle={String(name).toLowerCase().includes(needle) ? "" : needle} depth={depth + 1} />
            ))}
          </ul>
        ) : null}
      </li>
    );
  }
  return (
    <li className="fw-diag-leaf">
      <span className="fw-diag-key">{name}</span> <span className="fw-diag-value">{String(value)}</span>
    </li>
  );
}

export function FirewallStatistics() {
  const initial = statisticTabs.some((tab) => tab.id === sessionTab()) ? sessionTab() : "info";
  const [tab, setTab] = useState(initial);
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(false);
  const [needle, setNeedle] = useState("");
  const [version, setVersion] = useState(0);
  const search = useDebounced(needle, 250).trim().toLowerCase();

  useEffect(() => {
    let live = true;
    setLoading(true);
    getJson(`/api/diagnostics/firewall/pf_statistics/${tab}`)
      .catch(() => null)
      .then((body) => {
        if (!live) return;
        setData(body);
        setLoading(false);
      });
    return () => {
      live = false;
    };
  }, [tab, version]);

  return (
    <>
      <Tabs
        tabs={statisticTabs}
        active={tab}
        onChange={(id) => {
          if (id === tab) setVersion((v) => v + 1);
          setTab(id);
          rememberTab(id);
        }}
      />
      <section className="panel">
        <header className="panel-head">
          <input className="fw-diag-treesearch" value={needle} placeholder="search" aria-label="search" onChange={(event) => setNeedle(event.target.value)} />
          <div className="grow" />
          <button type="button" className="icon" title="Refresh" aria-label="Refresh" onClick={() => setVersion((v) => v + 1)}>
            <RefreshCw size={15} className={loading ? "spin" : ""} />
          </button>
        </header>
        <div className="fw-diag-tree">
          {data && typeof data === "object" ? (
            <ul>
              {Object.entries(data).map(([key, value]) => (
                <TreeNode key={`${tab}-${key}`} name={key} value={value} needle={search} depth={0} />
              ))}
            </ul>
          ) : loading ? (
            <p className="faint">Loading…</p>
          ) : (
            <p className="faint">No data.</p>
          )}
        </div>
      </section>
    </>
  );
}

function sessionTab() {
  try {
    return sessionStorage.getItem("opn-fw-statistics-tab") ?? "";
  } catch {
    return "";
  }
}

function rememberTab(id) {
  try {
    sessionStorage.setItem("opn-fw-statistics-tab", id);
  } catch {
    // storage blocked: the page opens on "info" next time
  }
}

export const pages = {
  "/ui/diagnostics/firewall/states": { feature: null, parts: [{ type: "fwStates" }] },
  "/ui/diagnostics/firewall/pf_top": { feature: null, parts: [{ type: "fwSessions" }] },
  "/ui/diagnostics/firewall/statistics": { feature: null, parts: [{ type: "fwStatistics" }] },
};

export const parts = {
  fwStates: FirewallStates,
  fwSessions: FirewallSessions,
  fwStatistics: FirewallStatistics,
};
