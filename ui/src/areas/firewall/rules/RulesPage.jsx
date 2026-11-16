// Firewall: Rules (filter_rule.volt, 26.7). One server-side search per load,
// grouped into the rule-type buckets PHP builds in its responseHandler
// (automatic, floating, group, interface, automatic), optionally with
// category folders, plus the inspect (statistics) mode.
import { useCallback, useEffect, useMemo, useRef, useState, useTransition } from "react";
import {
  ArrowLeft, Bell, BellOff, ChevronDown, ChevronRight, ChevronsDown, CopyPlus, Eye, Globe, Layers, Link2, ListChecks,
  LoaderCircle, Network, Pencil, Play, Plus, RefreshCw, Search, Settings, Sheet, Workflow, EthernetPort, SquareCheck, Square, Tag,
  Trash2, Upload, Wand2, X, XCircle, Zap, ArrowRight, ArrowLeftRight, CircleX,
} from "lucide-react";
import { Modal, useToast } from "../../../components/ui.jsx";
import { failure, getJson, postJson } from "../../../lib/api.js";
import { urlHash } from "../../../lib/router.js";
import { ApplyButton, DirtyBanner } from "../kit.jsx";
import { RuleDialog, loadSelectors } from "./RuleDialog.jsx";
import "./rules.css";

const API = "/api/firewall/filter";

const ruleTypes = [
  { idx: 0, uuid: "auto0", label: "Automatically generated rules", Icon: Wand2, tooltip: "Automatically generated rules", tone: "fw-r-muted", groupType: null },
  { idx: 2, uuid: "floating", label: "Floating rules", Icon: Layers, tooltip: "Floating rule", tone: "fw-r-primary", groupType: "floating" },
  { idx: 3, uuid: "group", label: "Group rules", Icon: Workflow, tooltip: "Group rule", tone: "fw-r-warning", groupType: "groups" },
  { idx: 4, uuid: "interface", label: "Interface rules", Icon: EthernetPort, tooltip: "Interface rule", tone: "fw-r-info", groupType: "interfaces" },
  { idx: 5, uuid: "auto1", label: "Automatically generated rules", Icon: Wand2, tooltip: "Automatically generated rules", tone: "fw-r-muted", groupType: null },
];

// filter_rule.volt advancedFieldIds (FilterController::getAdvancedIds) with their column labels
const advancedFields = [
  ["icmptype", "ICMP type"], ["icmp6type", "ICMPv6 type"], ["nosync", "No XMLRPC Sync"], ["allowopts", "Allow options"],
  ["tcpflags1", "TCP flags"], ["tcpflags2", "TCP flags [out of]"], ["tcpflags_any", "TCP flags [any flags]"], ["sched", "Schedule"],
  ["divert-to", "Divert-to"], ["statetype", "State type"], ["state-policy", "State policy"], ["nopfsync", "No pfsync"],
  ["statetimeout", "State timeout"], ["udp-first", "UDP first"], ["udp-single", "UDP single"], ["udp-multiple", "UDP multiple"],
  ["adaptivestart", "Adaptive start"], ["adaptiveend", "Adaptive end"], ["max", "Max states"], ["max-src-nodes", "Max source nodes"],
  ["max-src-states", "Max source states"], ["max-src-conn", "Max source connections"], ["max-src-conn-rate", "Max new connections"],
  ["max-src-conn-rates", "Max new connections [s]"], ["overload", "Overload table"], ["shaper1", "Traffic shaper"],
  ["shaper2", "Traffic shaper [reverse direction]"], ["disablereplyto", "Disable reply-to"], ["replyto", "Reply-to"],
  ["prio", "Match priority"], ["set-prio", "Set priority"], ["set-prio-low", "Set priority [low-delay]"], ["tos", "Match TOS / DSCP"],
  ["tag", "Set local tag"], ["tagged", "Match local tag"],
];
const advancedDefaults = ["0", "none", "any", "default", "keep"];

const read = (key) => {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
};
const write = (key, value) => {
  try {
    localStorage.setItem(key, value);
  } catch {
    // storage blocked: the toggle only lasts for this page view
  }
};

function takeInterfaceHint() {
  // getUrlHash('interface'): /ui/firewall/filter/#interface=lan (the menu search entries).
  const fromUrl = urlHash("interface");
  if (fromUrl) return decodeURIComponent(fromUrl);
  try {
    const value = sessionStorage.getItem("opn-fw-interface");
    sessionStorage.removeItem("opn-fw-interface");
    return value;
  } catch {
    return null;
  }
}

const hasUuid = (row) => String(row.uuid ?? "").includes("-");
const typeDigit = (row) => Number(String(row.sort_order ?? "").charAt(0));

function byteFormat(value, isNumber) {
  const units = isNumber ? ["", "k", "M", "G", "T"] : ["B", "KB", "MB", "GB", "TB"];
  const base = isNumber ? 1000 : 1024;
  let n = Number(value);
  let unit = 0;
  while (Math.abs(n) >= base && unit < units.length - 1) {
    n /= base;
    unit += 1;
  }
  return `${unit ? n.toFixed(1) : n}${isNumber ? units[unit] : ` ${units[unit]}`}`;
}

/** PHP responseHandler: rule-type buckets, then (tree view) category folders. */
function bucketize(rows, tree) {
  const buckets = ruleTypes.map((type) => ({ ...type, isGroup: true, children: [] }));
  const indexMap = {};
  let lastBucketId = null;
  for (const row of rows) {
    let bucket = buckets.find((b) => b.idx === typeDigit(row));
    if (!bucket) continue;
    const categoryLabel = row["%categories"] || row.categories || "";
    if (tree && row.is_automatic !== true && categoryLabel !== "") {
      const names = (row.category_colors ?? []).map((cat) => cat.name).join(", ") || categoryLabel;
      const bucketId = `${bucket.uuid}category${String(categoryLabel).replace(/[^a-z0-9]/gi, "")}`;
      if (!(bucketId in indexMap)) indexMap[bucketId] = 0;
      if (bucketId !== lastBucketId && lastBucketId !== null) indexMap[lastBucketId] += 1;
      const id = `${bucketId}${indexMap[bucketId]}`;
      let folder = bucket.children.find((child) => child.uuid === id);
      if (!folder) {
        folder = { uuid: id, isGroup: true, folder: true, label: names, category_colors: row.category_colors, children: [] };
        bucket.children.push(folder);
      }
      lastBucketId = bucketId;
      folder.children.push(row);
      continue;
    }
    bucket.children.push(row);
  }
  return buckets.filter((bucket) => bucket.children.length);
}

function Tip({ title, children, className = "" }) {
  return (
    <span className={`fw-r-tip ${className}`} title={title}>
      {children}
    </span>
  );
}

function CategoryIcons({ row }) {
  return (row.category_colors ?? []).map((cat) => (
    <Tip key={cat.uuid ?? cat.name} title={cat.name}>
      <Tag size={14} style={cat.color ? { color: cat.color } : undefined} />
    </Tip>
  ));
}

function RuleIcons({ row }) {
  const type = ruleTypes.find((t) => t.idx === typeDigit(row));
  const used = advancedFields
    .map(([id, label]) => [label, row[`%${id}`] ?? row[id]])
    .filter(([, value]) => {
      if (value === undefined || value === null || typeof value === "object") return false;
      const lower = String(value).toLowerCase().trim();
      return !(lower === "" || advancedDefaults.some((prefix) => lower.startsWith(prefix)));
    })
    .map(([label, value]) => `${label}: ${value}`);
  const action = row.action === "block" ? <XCircle size={15} className="fw-r-danger" /> : row.action === "reject" ? <CircleX size={15} className="fw-r-danger" /> : <Play size={15} className="fw-r-success" />;
  const direction = row.direction === "in" ? <ArrowRight size={15} className="fw-r-info" /> : row.direction === "out" ? <ArrowLeft size={15} /> : <ArrowLeftRight size={15} />;
  return (
    <span className="fw-r-icons">
      {type ? <Tip title={type.tooltip}><type.Icon size={15} className={type.tone} /></Tip> : null}
      <Tip title={row["%action"] ?? row.action}>{action}</Tip>
      <Tip title={row["%direction"] ?? row.direction}>{direction}</Tip>
      <Tip title={String(row.quick) === "0" || row.quick === false ? "Last match" : "First match"}>
        <Zap size={15} className={String(row.quick) === "0" || row.quick === false ? "fw-r-muted" : "fw-r-warning"} />
      </Tip>
      <Tip title={used.length ? `Advanced mode enabled\n${used.join("\n")}` : "Advanced mode disabled"}>
        <Settings size={15} className={used.length ? "fw-r-warning" : "fw-r-muted"} />
      </Tip>
    </span>
  );
}

const anyText = (row, id) => (row[id] !== undefined && !["", "any", "None", "inet46"].includes(row[id]) ? row[`%${id}`] || row[id] : "*");

function Interfaces({ row }) {
  const value = row["%interface"] || row.interface || "";
  if (value === "") return "*";
  if (!value.includes(",")) return `${String(row.interfacenot) === "1" ? "! " : ""}${value}`;
  const list = value.split(",");
  return (
    <Tip title={list.join("\n")}>
      <span className="fw-badge">{list.length}</span> <Network size={14} />
    </Tip>
  );
}

function AliasCell({ row, id }) {
  const value = row[id] ?? "";
  const negated = String(row[id.replace("net", "not")]) === "1" ? "! " : "";
  if (typeof value !== "string") return "";
  if (!value || value === "any") return `${negated}*`;
  const meta = row[`alias_meta_${id}`] ?? [];
  return (
    <>
      {negated}
      {meta.map((item, index) => (
        <span key={`${item.value}-${index}`}>
          {index ? ", " : ""}
          {item.isAlias ? (
            <>
              <span className="fw-alias" title={(item.summary || item.description || item.value || "").replace(/<br\/?>/g, "\n").replace(/<[^>]+>/g, "")}>
                {item.value}
              </span>{" "}
              <a href="#/ui/firewall/alias" title="Edit alias" aria-label="Edit alias">
                <ListChecks size={13} />
              </a>
            </>
          ) : (
            item["%value"]
          )}
        </span>
      ))}
    </>
  );
}

function Statistics({ row }) {
  const parts = [
    ["States", row.states, true, `#/ui/diagnostics/firewall/states!${row.uuid ?? ""}`],
    ["Evaluations", row.evaluations, true],
    ["Packets", row.packets, true],
    ["Bytes", row.bytes, false],
  ].filter(([, value]) => value && String(value) !== "0");
  return (
    <span className="fw-r-stats">
      {parts.map(([title, value, isNumber, link]) => {
        const text = byteFormat(parseInt(value, 10), isNumber);
        return (
          <span key={title} title={`${title}: ${Number(value).toLocaleString()}`}>
            {link ? <a href={link} target="_blank" rel="noopener noreferrer">{title.charAt(0)} {text}</a> : `${title.charAt(0)} ${text}`}
          </span>
        );
      })}
    </span>
  );
}

function Confirm({ title, message, onYes, onNo }) {
  return (
    <Modal
      title={title}
      onClose={onNo}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onNo}>Cancel</button>
          <button type="button" className="btn danger" onClick={onYes}>Yes</button>
        </>
      }
    >
      <p className="fw-r-confirm">{message}</p>
    </Modal>
  );
}

function ImportDialog({ onClose, onDone }) {
  const toast = useToast();
  const [text, setText] = useState("");
  const [result, setResult] = useState(null);
  const [pending, start] = useTransition();
  return (
    <Modal
      title="Import rules"
      onClose={onClose}
      wide
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Close</button>
          <button
            type="button"
            className="btn primary"
            disabled={!text || pending}
            onClick={() =>
              start(async () => {
                const data = await postJson(`${API}/upload_rules`, { payload: text });
                setResult(data);
                if (data?.status === "failed") toast("Import failed.", "bad");
                else onDone();
              })
            }
          >
            {pending ? <LoaderCircle size={15} className="spin" /> : <Upload size={15} />} Import
          </button>
        </>
      }
    >
      <div className="fw-r-import">
        <input
          type="file"
          accept=".csv,text/csv"
          onChange={(event) => {
            const file = event.target.files?.[0];
            if (file) file.text().then(setText);
          }}
        />
        <textarea rows={8} value={text} onChange={(event) => setText(event.target.value)} placeholder="@uuid;enabled;interface;..." spellCheck={false} />
        {result ? (
          <div className="fw-r-import-result">
            <p>
              Inserted {result.inserted ?? 0}, updated {result.updated ?? 0}.
            </p>
            {(result.validations ?? []).length ? (
              <table>
                <thead>
                  <tr><th>Row</th><th>Field</th><th>Message</th></tr>
                </thead>
                <tbody>
                  {result.validations.map((item, index) => (
                    <tr key={index}>
                      <td>{item.sequence ?? ""}</td>
                      <td>{item.field ?? ""}</td>
                      <td>{item.message}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : null}
          </div>
        ) : null}
      </div>
    </Modal>
  );
}

const rowCounts = [500, 20, 50, 100, 200, 1000, 2000, -1];

export function FirewallRules() {
  const toast = useToast();
  const [ifaceList, setIfaceList] = useState(null);
  const [hint] = useState(() => takeInterfaceHint());
  const [iface, setIface] = useState(hint);
  // The volt's first grid request uses the #interface= hint (pendingUrlInterface) even when
  // the selector cannot show it and falls back to "any"; later requests use the selector.
  const firstSearch = useRef(true);
  const [categoryRows, setCategoryRows] = useState([]);
  const [categories, setCategories] = useState([]);
  const [inspect, setInspect] = useState(() => read("firewall_rule_inspect") === "1");
  const [tree, setTree] = useState(() => read("firewall_rule_tree") === "1");
  // initialSearchPhrase: getUrlHash('search'), e.g. from firewall_rule_lookup.php.
  const [phrase, setPhrase] = useState(() => urlHash("search") || "");
  const [search, setSearch] = useState(() => urlHash("search") || "");
  const [rowCount, setRowCount] = useState(500);
  const [page, setPage] = useState(1);
  const [data, setData] = useState({ rows: [], total: 0 });
  const [loading, setLoading] = useState(true);
  const [version, setVersion] = useState(0);
  const [picked, setPicked] = useState(() => new Set());
  const [expanded, setExpanded] = useState({});
  const [editing, setEditing] = useState(null);
  const [confirm, setConfirm] = useState(null);
  const [importing, setImporting] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [, start] = useTransition();
  const prevGroupType = useRef(null);
  const timer = useRef(null);

  const loadOptions = useCallback(() => {
    getJson(`${API}/get_interface_list`).then((list) => {
      setIfaceList(list ?? {});
      setIface((current) => {
        const all = Object.values(list ?? {}).flatMap((group) => group.items ?? []);
        return current && all.some((item) => item.value === current) ? current : "__any";
      });
    });
    // filter_rule.volt loads the categories and the dialog's network/port pickers up front (GET).
    getJson(`${API}/list_categories`).then((cats) => setCategoryRows(cats?.rows ?? []));
    loadSelectors(true);
  }, []);

  useEffect(loadOptions, [loadOptions]);

  useEffect(() => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      setSearch(phrase);
      setPage(1);
    }, 300);
    return () => clearTimeout(timer.current);
  }, [phrase]);

  const groupType = useMemo(() => {
    if (!ifaceList || !iface) return null;
    return Object.entries(ifaceList).find(([, group]) => (group.items ?? []).some((item) => item.value === iface))?.[0] ?? null;
  }, [ifaceList, iface]);

  useEffect(() => {
    if (!ifaceList || !iface) return undefined;
    let live = true;
    const request = { current: page, rowCount, sort: {}, searchPhrase: search };
    if (categories.length) request.category = categories;
    const wanted = firstSearch.current && hint && iface === "__any" ? hint : iface;
    firstSearch.current = false;
    if (wanted === "__floating") request.interface = "";
    else if (wanted !== "__any") request.interface = wanted;
    if (inspect) request.show_all = true;
    setLoading(true);
    postJson(`${API}/search_rule`, request)
      .catch((error) => ({ rows: [], total: 0, errorMessage: String(error.message ?? error) }))
      .then((response) => {
        if (!live) return;
        setData(response ?? { rows: [] });
        setLoading(false);
        setPicked(new Set());
      });
    return () => {
      live = false;
    };
  }, [ifaceList, iface, hint, categories, inspect, search, page, rowCount, version]);

  // expansion: automatic buckets closed, the selected type (or all for "any") open
  useEffect(() => {
    setExpanded((current) => {
      const next = { ...current };
      for (const type of ruleTypes) {
        if (type.uuid === "auto0" || type.uuid === "auto1") next[type.uuid] = current[type.uuid] ?? false;
        else if (type.groupType === groupType || groupType === "any") next[type.uuid] = true;
        else if (groupType !== prevGroupType.current) next[type.uuid] = false;
      }
      prevGroupType.current = groupType;
      return next;
    });
  }, [groupType, data]);

  const buckets = useMemo(() => bucketize(data?.rows ?? [], tree), [data, tree]);
  const reload = () => setVersion((v) => v + 1);
  const changed = () => {
    setDirty(true);
    reload();
  };

  const post = (url, body, done) =>
    start(async () => {
      const response = await postJson(url, body);
      if (response?.errorMessage) toast(response.errorMessage, "bad");
      else if (response?.result === "failed" || response?.status === "error") toast(failure(response, "The request failed."), "bad");
      else done?.(response);
      changed();
    });

  function moveBefore(target) {
    if (picked.size !== 1) {
      toast("Please select exactly one rule to move.", "bad");
      return;
    }
    const selected = [...picked][0];
    if (selected === target.uuid) {
      toast("Cannot move a rule before itself.", "bad");
      return;
    }
    post(`${API}/move_rule_before/${selected}/${target.uuid}`, {});
  }

  const toggleRule = (row) => post(`${API}/toggle_rule/${row.uuid}/${row.enabled === "1" ? 0 : 1}`, {});
  const toggleLog = (row) => post(`${API}/toggle_rule_log/${row.uuid}/${String(Number(row.log) ^ 1)}`, {});
  const bulkToggle = (enabled) => post(`${API}/toggle_rule/${[...picked].join(",")}/${enabled}`, {});
  const remove = (uuids) =>
    setConfirm({
      title: "Delete",
      message: uuids.length === 1 ? "Do you really want to delete this rule?" : `Do you really want to delete the ${uuids.length} selected rules?`,
      onYes: () => {
        setConfirm(null);
        post(`${API}/del_rule/${uuids.join(",")}`, {});
      },
    });

  const allUuids = (data?.rows ?? []).filter(hasUuid).map((row) => row.uuid);
  const allPicked = allUuids.length > 0 && allUuids.every((uuid) => picked.has(uuid));
  const total = Number(data?.total ?? 0);
  const pages = rowCount > 0 ? Math.max(1, Math.ceil(total / rowCount)) : 1;
  const columnCount = 14 + (inspect ? 1 : 0);
  const ifaceLabel = Object.values(ifaceList ?? {}).flatMap((group) => group.items ?? []).find((item) => item.value === iface)?.label ?? "";
  const emptyBanner = !loading && (groupType === "groups" || groupType === "interfaces") && !buckets.some((b) => b.groupType === groupType);

  function renderRow(row, depth) {
    const own = hasUuid(row);
    const logOn = row.log === "1" || row.log === true;
    return (
      <tr key={row.uuid} className={row.enabled === "0" ? "off fw-r-disabled" : ""}>
        <td className="pick">
          {own ? (
            <input
              type="checkbox"
              aria-label="Select rule"
              checked={picked.has(row.uuid)}
              onChange={() =>
                setPicked((current) => {
                  const next = new Set(current);
                  next.has(row.uuid) ? next.delete(row.uuid) : next.add(row.uuid);
                  return next;
                })
              }
            />
          ) : null}
        </td>
        <td className="fw-r-cat" style={{ paddingLeft: `${8 + depth * 14}px` }}>
          <CategoryIcons row={row} />
        </td>
        <td className="narrow">
          {own ? (
            <button type="button" className="icon" title={row.enabled === "1" ? "Enabled" : "Disabled"} aria-label={row.enabled === "1" ? "Disable rule" : "Enable rule"} onClick={() => toggleRule(row)}>
              {row.enabled === "1" ? <SquareCheck size={16} /> : <Square size={16} className="fw-r-muted" />}
            </button>
          ) : null}
        </td>
        <td>
          <RuleIcons row={row} />
        </td>
        <td><Interfaces row={row} /></td>
        <td>{anyText(row, "ipprotocol")}</td>
        <td>{anyText(row, "protocol")}</td>
        <td><AliasCell row={row} id="source_net" /></td>
        <td><AliasCell row={row} id="source_port" /></td>
        <td><AliasCell row={row} id="destination_net" /></td>
        <td><AliasCell row={row} id="destination_port" /></td>
        <td>{anyText(row, "gateway")}</td>
        <td className="fw-r-descr">
          {row.description}
          {typeof row.sched === "string" && row.sched ? <span className="fw-r-sched"> ({row.sched} <a href="#/firewall_schedule.php" title="Edit">schedule</a>)</span> : null}
        </td>
        {inspect ? <td><Statistics row={row} /></td> : null}
        <td className="actions">
          {own ? (
            <>
              <button type="button" className="icon" title="Move selected rule before this rule" aria-label="Move selected rule before this rule" onClick={() => moveBefore(row)}>
                <ArrowLeft size={15} />
              </button>
              <button type="button" className="icon" title={logOn ? "Disable Logging" : "Enable Logging"} aria-label={logOn ? "Disable Logging" : "Enable Logging"} onClick={() => toggleLog(row)}>
                {logOn ? <Bell size={15} /> : <BellOff size={15} />}
              </button>
              <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => setEditing({ uuid: row.uuid })}>
                <Pencil size={15} />
              </button>
              <button type="button" className="icon" title="Clone" aria-label="Clone" onClick={() => setEditing({ uuid: row.uuid, copy: true })}>
                <CopyPlus size={15} />
              </button>
              <button type="button" className="icon danger" title="Delete" aria-label="Delete" onClick={() => remove([row.uuid])}>
                <Trash2 size={15} />
              </button>
            </>
          ) : row.ref ? (
            <a className="icon" href={`#/${String(row.ref).replace(/^\//, "").replace("#", "!")}`} target="_blank" rel="noopener noreferrer" title="Lookup rule reference" aria-label="Lookup rule reference">
              <Link2 size={15} />
            </a>
          ) : null}
          {logOn ? (
            <a className="icon" href={`#/ui/diagnostics/firewall/log!${new URLSearchParams({ field: "rid", operator: "=", value: row.uuid ?? "" })}`} target="_blank" rel="noopener noreferrer" title="View log entries for this rule" aria-label="View log entries for this rule">
              <Search size={15} />
            </a>
          ) : null}
        </td>
      </tr>
    );
  }

  function renderBucket(bucket, depth) {
    const open = bucket.folder ? expanded[bucket.uuid] !== false : Boolean(expanded[bucket.uuid]);
    const Toggle = open ? ChevronDown : ChevronRight;
    return [
      <tr key={`b-${bucket.uuid}`} className="fw-r-bucket">
        <td colSpan={columnCount}>
          <button type="button" className="fw-r-bucket-btn" style={{ paddingLeft: `${depth * 14}px` }} onClick={() => setExpanded((current) => ({ ...current, [bucket.uuid]: !open }))} aria-expanded={open}>
            <Toggle size={15} />
            {bucket.folder ? (
              <>
                <CategoryIcons row={bucket} /> <strong>{bucket.label}</strong>
              </>
            ) : (
              <>
                <bucket.Icon size={15} className={bucket.tone} /> <strong>{bucket.label}</strong>
              </>
            )}
          </button>
        </td>
      </tr>,
      ...(open ? bucket.children.flatMap((child) => (child.isGroup ? renderBucket(child, depth + 1) : [renderRow(child, depth + 1)])) : []),
    ];
  }

  const allBucketIds = buckets.flatMap((bucket) => [bucket.uuid, ...bucket.children.filter((child) => child.isGroup).map((child) => child.uuid)]);
  const anyCollapsed = allBucketIds.some((id) => (id.includes("category") ? expanded[id] === false : !expanded[id]));

  return (
    <>
      {dirty ? <DirtyBanner url={`${API}/apply`} onDone={() => { setDirty(false); loadOptions(); }} /> : null}
      <section className="panel grid fw-grid fw-rules">
        <header className="panel-head fw-r-toolbar">
          <label className="fw-r-select" title="Interface">
            <Globe size={15} />
            <select
              aria-label="Interface"
              value={iface ?? ""}
              onChange={(event) => {
                setIface(event.target.value);
                setPage(1);
                // As the volt: history.replaceState(..., `#interface=${value}`).
                const base = window.location.hash.replace(/^#/, "").split("!")[0];
                history.replaceState(null, "", `#${base}!interface=${encodeURIComponent(event.target.value)}`);
              }}
            >
              {Object.entries(ifaceList ?? {}).map(([key, group]) => (
                <optgroup key={key} label={group.label}>
                  {(group.items ?? []).map((item) => (
                    <option key={item.value} value={item.value}>{item.label}</option>
                  ))}
                </optgroup>
              ))}
            </select>
          </label>
          <CategoryFilter rows={categoryRows} value={categories} onChange={(next) => { setCategories(next); setPage(1); }} />
          <button type="button" className={inspect ? "btn primary" : "btn"} title="Show rule statistics" aria-pressed={inspect} onClick={() => { write("firewall_rule_inspect", inspect ? "0" : "1"); setInspect(!inspect); }}>
            <Eye size={15} />
          </button>
          <button type="button" className={tree ? "btn primary" : "btn"} title="Show categories as folders" aria-pressed={tree} onClick={() => { write("firewall_rule_tree", tree ? "0" : "1"); setTree(!tree); }}>
            <Tag size={15} />
          </button>
          <button
            type="button"
            className="btn"
            title="Expand/Collapse all"
            onClick={() => setExpanded(Object.fromEntries(allBucketIds.map((id) => [id, anyCollapsed])))}
          >
            <ChevronsDown size={15} />
          </button>
          <div className="grow" />
          <label className="search-box">
            <Search size={15} />
            <input value={phrase} placeholder="Search" aria-label="Search" onChange={(event) => setPhrase(event.target.value)} />
          </label>
          <button type="button" className="icon" title="Refresh" aria-label="Refresh" onClick={reload}>
            <RefreshCw size={15} className={loading ? "spin" : ""} />
          </button>
          <select aria-label="Rows per page" value={rowCount} onChange={(event) => { setRowCount(Number(event.target.value)); setPage(1); }}>
            {rowCounts.map((n) => <option key={n} value={n}>{n > 0 ? n : "All"}</option>)}
          </select>
        </header>
        {data?.errorMessage ? <div className="notice bad"><p>{data.errorMessage}</p></div> : null}
        {emptyBanner ? (
          <div className="fw-r-banner" role="status">
            No {ifaceLabel} rules have been defined. All incoming connections on this interface will be blocked until you add a pass rule. Exceptions for automatically generated or floating rules may apply.
          </div>
        ) : null}
        <div className={loading ? "table-wrap stale" : "table-wrap"}>
          <table className="fw-r-table">
            <thead>
              <tr>
                <th className="pick">
                  <input type="checkbox" aria-label="Select all" checked={allPicked} onChange={() => setPicked(allPicked ? new Set() : new Set(allUuids))} />
                </th>
                <th title="Categories"><Tag size={14} /></th>
                <th className="narrow" title="Enabled"><SquareCheck size={14} /></th>
                <th>Icons</th>
                <th title="Network interface"><Network size={14} /></th>
                <th>Version</th>
                <th>Protocol</th>
                <th>Source</th>
                <th>Port</th>
                <th>Destination</th>
                <th>Port</th>
                <th>Gateway</th>
                <th>Description</th>
                {inspect ? (
                  <th>
                    <span title="Statistics"><Eye size={14} /></span>{" "}
                    <button type="button" className="icon" title="Refresh" aria-label="Refresh statistics" onClick={() => post(`${API}/flush_inspect_cache`, {}, () => {})}>
                      <RefreshCw size={13} />
                    </button>
                  </th>
                ) : null}
                <th className="actions">Commands</th>
              </tr>
            </thead>
            <tbody>
              {buckets.flatMap((bucket) => renderBucket(bucket, 0))}
              {!buckets.length && !loading ? (
                <tr>
                  <td colSpan={columnCount} className="empty">No results found!</td>
                </tr>
              ) : null}
            </tbody>
          </table>
        </div>
        <footer className="grid-foot">
          <button type="button" className="btn primary" title="Add" onClick={() => setEditing({
            uuid: null,
            // like the volt "opnsense_bootgrid_mapped" hook: new rules take the selected interface and categories
            presets: {
              ...(iface && !iface.startsWith("__") ? { interface: iface } : {}),
              ...(categories.length ? { categories: categories.join(",") } : {}),
            },
          })}>
            <Plus size={15} /> Add
          </button>
          <button type="button" className="icon" title="Enable selected" aria-label="Enable selected" disabled={!picked.size} onClick={() => bulkToggle(1)}>
            <SquareCheck size={15} />
          </button>
          <button type="button" className="icon" title="Disable selected" aria-label="Disable selected" disabled={!picked.size} onClick={() => bulkToggle(0)}>
            <Square size={15} />
          </button>
          <button type="button" className="icon danger" title="Delete selected" aria-label="Delete selected" disabled={!picked.size} onClick={() => remove([...picked])}>
            <Trash2 size={15} />
          </button>
          <button type="button" className="icon" title="Import csv" aria-label="Import csv" onClick={() => setImporting(true)}>
            <Upload size={15} />
          </button>
          <a className="icon" href={`${API}/download_rules`} target="_blank" rel="noreferrer" title="Export as csv" aria-label="Export as csv">
            <Sheet size={15} />
          </a>
          <div className="grow" />
          <span className="faint small">
            {total ? `Showing ${rowCount > 0 ? (page - 1) * rowCount + 1 : 1} to ${rowCount > 0 ? Math.min(total, page * rowCount) : total} of ${total} entries` : "Showing 0 to 0 of 0 entries"}
          </span>
          <button type="button" className="icon" aria-label="Previous page" disabled={page <= 1} onClick={() => setPage(page - 1)}>
            <ChevronRight size={16} style={{ transform: "rotate(180deg)" }} />
          </button>
          <button type="button" className="icon" aria-label="Next page" disabled={page >= pages} onClick={() => setPage(page + 1)}>
            <ChevronRight size={16} />
          </button>
        </footer>
      </section>
      <section className="panel fw-section">
        <ApplyButton url={`${API}/apply`} dirty={dirty} onDone={() => { setDirty(false); loadOptions(); }} />
      </section>
      {editing ? (
        <RuleDialog
          uuid={editing.uuid}
          copy={editing.copy}
          presets={editing.presets}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            changed();
          }}
        />
      ) : null}
      {confirm ? <Confirm {...confirm} onNo={() => setConfirm(null)} /> : null}
      {importing ? <ImportDialog onClose={() => setImporting(false)} onDone={changed} /> : null}
    </>
  );
}

function CategoryFilter({ rows, value, onChange }) {
  const [open, setOpen] = useState(false);
  const names = rows.filter((row) => value.includes(row.uuid)).map((row) => row.name);
  return (
    <div className="fw-r-catfilter">
      <button type="button" className="btn" aria-expanded={open} onClick={() => setOpen(!open)} title="Categories">
        <Tag size={15} /> {names.length ? names.join(", ") : "Categories"} <ChevronDown size={14} />
      </button>
      {open ? (
        <div className="fw-r-menu" role="listbox" aria-label="Categories">
          {rows.length ? null : <p className="faint small">No categories</p>}
          {rows.map((row) => (
            <label key={row.uuid} className="fw-r-menu-item">
              <input
                type="checkbox"
                checked={value.includes(row.uuid)}
                onChange={() => onChange(value.includes(row.uuid) ? value.filter((item) => item !== row.uuid) : [...value, row.uuid])}
              />
              {row.name}
              {row.used > 0 ? <span className="fw-r-count" style={row.color ? { background: `#${row.color}` } : undefined}>{row.used}</span> : null}
            </label>
          ))}
          {value.length ? (
            <button type="button" className="btn" onClick={() => onChange([])}>
              <X size={13} /> Clear
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
