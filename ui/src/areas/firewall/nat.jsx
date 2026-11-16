// Firewall: NAT: Source NAT, Destination NAT, One-to-One NAT and NPTv6
// (nat_rule.volt, shared by the four pages in 26.7).
import { urlHash } from "../../lib/router.js";
import { useEffect, useMemo, useRef, useState, useTransition } from "react";
import {
  ArrowLeft, Bell, BellOff, ChevronDown, ChevronRight, ChevronsDown, CopyPlus, Download, Layers, Link as LinkIcon, List,
  LoaderCircle, Network, Pencil, Plus, RefreshCw, Search, Square, SquareCheck, Tag, Trash2, Upload, Wand2,
} from "lucide-react";
import { Switch, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson, session } from "../../lib/api.js";
import { MultiSelect, RecordDialog, columnsFromForm, formFields } from "./kit.jsx";
import "./nat/nat.css";

const PAGES = {
  source_nat: { form: "Firewall/dialogSNatRule", categoryKey: "categories" },
  d_nat: { form: "Firewall/dialogDNatRule", categoryKey: "category" },
  one_to_one: { form: "Firewall/dialogOneToOneRule", categoryKey: "categories" },
  npt: { form: "Firewall/dialogNptRule", categoryKey: "categories" },
};

// Rule type buckets (ruleTypeMap in nat_rule.volt).
const RULE_TYPES = [
  { idx: 100000, uuid: "auto0", label: "Automatically generated rules", icon: Wand2, expanded: false },
  { idx: 400000, uuid: "interface", label: "Interface rules", icon: Network, expanded: true },
  { idx: 500000, uuid: "auto1", label: "Automatically generated rules", icon: Wand2, expanded: false },
];

const ROW_COUNTS = [500, 20, 50, 100, 200, 1000, 2000, -1];

const isManaged = (row) => typeof row.uuid === "string" && row.uuid.includes("-");

function readTree(key) {
  try {
    return localStorage.getItem(key) === "1";
  } catch {
    return false;
  }
}

function writeTree(key, on) {
  try {
    localStorage.setItem(key, on ? "1" : "0");
  } catch {
    // storage blocked: the folder view only lasts for this visit
  }
}

const stripHtml = (html) => String(html ?? "").replace(/<br\s*\/?>/gi, "\n").replace(/<[^>]+>/g, "");

// ---------- network / port selector (replaceInputWithSelector) ----------

/**
 * A select over list_{network,port}_select_options groups; "single" switches to
 * a free text input, as OPNsense's net_selector / port_selector do.
 */
export function NetSelector({ value, onChange, data, placeholder, singleLabel }) {
  const groups = Object.entries(data ?? {}).filter(([, group]) => group && typeof group === "object");
  const known = groups.some(([key, group]) => key !== "single" && group.items && !Array.isArray(group.items) && Object.prototype.hasOwnProperty.call(group.items, value));
  const [single, setSingle] = useState(!known && value !== "");
  const selected = single ? "__single" : known ? value : value === "" ? (groups.some(([, g]) => g.items && Object.prototype.hasOwnProperty.call(g.items, "")) ? "" : "__single") : "__single";
  return (
    <div className="fw-toolbar fw-netsel">
      <select
        value={selected}
        onChange={(event) => {
          if (event.target.value === "__single") {
            setSingle(true);
            onChange(known ? "" : value);
          } else {
            setSingle(false);
            onChange(event.target.value);
          }
        }}
      >
        {groups.map(([key, group]) =>
          key === "single" ? (
            <option key={key} value="__single">{singleLabel || group.label}</option>
          ) : (
            <optgroup key={key} label={group.label}>
              {Object.entries(Array.isArray(group.items) ? {} : group.items ?? {}).map(([item, label]) => (
                <option key={item} value={item}>{label}</option>
              ))}
            </optgroup>
          ),
        )}
      </select>
      {selected === "__single" ? (
        <input value={value} placeholder={placeholder || ""} spellCheck={false} onChange={(event) => onChange(event.target.value)} />
      ) : null}
    </div>
  );
}

// ---------- formatters ----------

function CategoryTags({ colors }) {
  return (colors ?? []).map((cat) => (
    <span key={cat.uuid ?? cat.name} className="fw-cat" title={cat.name}>
      <Tag size={14} style={cat.color ? { color: cat.color } : undefined} aria-label={cat.name} />
    </span>
  ));
}

function AliasCell({ row, column, entrypoint }) {
  const value = row[column] ?? "";
  const notKey = column.replace(/network|net/, "not");
  const negated = row[notKey] == 1 ? "! " : "";
  if (typeof value !== "string") return "";
  if (column === "local-port") return (!row["local-port"] ? row["destination.port"] : row["local-port"]) || "*";
  if (entrypoint === "source_nat" && column === "target" && value === "") return "Interface address";
  if (!value || value === "any") return `${negated}*`;
  const meta = row[`alias_meta_${column}`] ?? [];
  if (!meta.length) return negated + value;
  return (
    <>
      {negated}
      {meta.map((item, index) => (
        <span key={`${item.value}-${index}`}>
          {index ? ", " : ""}
          {item.isAlias ? (
            <>
              <span className="fw-alias" title={stripHtml(item.summary || item.description || item.value)}>{item.value}</span>{" "}
              <a href="#/ui/firewall/alias" title="Edit alias" aria-label={`Edit alias ${item.value}`}>
                <List size={13} />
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

function InterfacesCell({ row, column }) {
  const text = row[`%${column}`] || row[column] || "";
  if (text === "") return "*";
  if (!text.includes(",")) return (row.interfacenot == 1 ? "! " : "") + text;
  const list = text.split(",");
  return (
    <span title={list.join("\n")} className="fw-nowrap">
      <span className="fw-badge">{list.length}</span> <Network size={14} />
    </span>
  );
}

function anyCell(row, column) {
  const value = row[column];
  return value !== "" && value !== "any" && value !== "None" && value != null ? row[`%${column}`] || value : "*";
}

// ---------- the page ----------

export function NatRules({ entrypoint }) {
  const page = PAGES[entrypoint];
  const toast = useToast();
  const base = `/api/firewall/${entrypoint}`;
  const api = useMemo(() => ({ search: `${base}/search_rule`, get: `${base}/get_rule`, set: `${base}/set_rule`, add: `${base}/add_rule`, del: `${base}/del_rule`, toggle: `${base}/toggle_rule` }), [base]);
  const columns = useMemo(() => columnsFromForm(page.form).filter((col) => col.visible !== false), [page.form]);
  const fields = useMemo(() => formFields(page.form), [page.form]);
  const treeKey = `${entrypoint}_tree`;

  const [data, setData] = useState({ rows: [], total: 0 });
  const [loading, setLoading] = useState(true);
  const [version, setVersion] = useState(0);
  // nat_rule.volt: initialSearchPhrase: getUrlHash('search').
  const [phrase, setPhrase] = useState(() => urlHash("search") || "");
  const [debounced, setDebounced] = useState(() => urlHash("search") || "");
  const [size, setSize] = useState(500);
  const [current, setCurrent] = useState(1);
  const [categories, setCategories] = useState([]);
  const [catFilter, setCatFilter] = useState("");
  const [tree, setTree] = useState(() => readTree(treeKey));
  const [expanded, setExpanded] = useState(() => Object.fromEntries(RULE_TYPES.map((type) => [type.uuid, type.expanded])));
  const [picked, setPicked] = useState(() => new Set());
  const [editing, setEditing] = useState(null);
  const [dirty, setDirty] = useState(false);
  const [mode, setMode] = useState(null);
  const [modeOptions, setModeOptions] = useState([]);
  const [netOptions, setNetOptions] = useState(null);
  const [portOptions, setPortOptions] = useState(null);
  const [applying, startApply] = useTransition();
  const fileRef = useRef(null);

  useEffect(() => {
    const id = setTimeout(() => setDebounced(phrase), 300);
    return () => clearTimeout(id);
  }, [phrase]);

  // SNAT mode form (frm_dialogSNatMode), the categories and the selector option lists.
  useEffect(() => {
    if (entrypoint === "source_nat") {
      getJson(`${base}/get`).then((response) => {
        const dict = response?.filter?.general?.snat_mode ?? {};
        const options = Object.entries(dict).map(([key, item]) => ({ key, label: item.value, selected: Number(item.selected) === 1 }));
        setModeOptions(options);
        setMode(options.find((opt) => opt.selected)?.key ?? "automatic");
      });
    }
    getJson(`${base}/list_network_select_options`).then(setNetOptions).catch(() => setNetOptions(null));
    getJson(`${base}/list_port_select_options`).then(setPortOptions).catch(() => setPortOptions(null));
  }, [base, entrypoint]);

  const loadCategories = () =>
    getJson(`${base}/list_categories`)
      .then((response) => setCategories(Array.isArray(response?.rows) ? response.rows : []))
      .catch(() => setCategories([]));
  useEffect(() => {
    loadCategories();
  }, [base]);

  const catList = catFilter ? catFilter.split(",") : [];
  useEffect(() => {
    let live = true;
    setLoading(true);
    const body = { current, rowCount: size, sort: {}, searchPhrase: debounced };
    if (catList.length) body.category = catList;
    postJson(api.search, body)
      .catch((error) => ({ rows: [], total: 0, errorMessage: String(error.message ?? error) }))
      .then((response) => {
        if (!live) return;
        setData(response ?? { rows: [] });
        setLoading(false);
      });
    return () => {
      live = false;
    };
  }, [api.search, current, size, debounced, catFilter, version]);

  const reload = () => setVersion((v) => v + 1);
  const changed = () => {
    setDirty(true);
    reload();
  };

  // ---- grouping (responseHandler) ----
  const rows = Array.isArray(data?.rows) ? data.rows : [];
  const buckets = useMemo(() => {
    const out = RULE_TYPES.map((type) => ({ ...type, children: [] }));
    const indexMap = {};
    let lastBucketId = null;
    for (const row of rows) {
      const bucket = out.find((type) => type.idx === Number(row.prio_group));
      if (!bucket) continue;
      const names = (row.category_colors ?? []).map((cat) => cat.name).join(", ");
      const label = row["%categories"] || names || "";
      if (tree && row.is_automatic !== true && label !== "") {
        const bucketId = `${bucket.uuid}category${label.replace(/[^a-z0-9]/gi, "")}`;
        if (!(bucketId in indexMap)) indexMap[bucketId] = 0;
        if (bucketId !== lastBucketId && lastBucketId !== null) indexMap[lastBucketId] += 1;
        const id = `${bucketId}${indexMap[bucketId]}`;
        let folder = bucket.children.find((child) => child.folder === id);
        if (!folder) {
          folder = { folder: id, label, colors: row.category_colors, children: [] };
          bucket.children.push(folder);
        }
        folder.children.push(row);
        lastBucketId = bucketId;
      } else {
        bucket.children.push(row);
      }
    }
    return out.filter((bucket) => bucket.children.length);
  }, [rows, tree]);

  const total = Number(data?.total ?? rows.length);
  const pages = size > 0 ? Math.max(1, Math.ceil(total / size)) : 1;
  const readonly = entrypoint === "source_nat" && mode === "automatic";
  const hidden = entrypoint === "source_nat" && (mode === null || mode === "disabled");
  const toggleColumn = entrypoint === "d_nat" ? "disabled" : "enabled";

  async function post(url, body) {
    const response = await postJson(url, body);
    if (response?.errorMessage) toast(failure(response, "Request failed."), "bad");
    return response;
  }

  function toggle(row) {
    post(`${api.toggle}/${row.uuid}`).then(changed);
  }

  /** UIBootgrid "enable/disable selected": explicit `toggle_rule/{uuids}/{1|0}` in batches of 40. */
  function toggleSelected(enable) {
    const ids = [...picked];
    if (!ids.length) return;
    const batches = [];
    for (let index = 0; index < ids.length; index += 40) batches.push(ids.slice(index, index + 40));
    Promise.all(batches.map((batch) => post(`${api.toggle}/${batch.join(",")}/${enable ? "1" : "0"}`))).then(changed);
  }

  function toggleLog(row) {
    post(`${base}/toggle_rule_log/${row.uuid}/${row.log == "1" ? 0 : 1}`).then((response) => {
      if (response?.status === "ok") changed();
    });
  }

  function moveBefore(row) {
    const selected = [...picked];
    if (selected.length !== 1) {
      toast("Please select exactly one rule to move.", "bad");
      return;
    }
    if (selected[0] === row.uuid) {
      toast("Cannot move a rule before itself.", "bad");
      return;
    }
    post(`${base}/move_rule_before/${selected[0]}/${row.uuid}`).then((response) => {
      if (response?.status === "ok") changed();
    });
  }

  function remove(uuids) {
    if (!window.confirm(uuids.length === 1 ? "Do you really want to delete this rule?" : `Do you really want to delete ${uuids.length} rules?`)) return;
    post(`${api.del}/${uuids.join(",")}`).then((response) => {
      if (response?.result !== "deleted") toast(failure(response, "The rule was not deleted."), "bad");
      setPicked(new Set());
      changed();
    });
  }

  function apply() {
    startApply(async () => {
      if (entrypoint === "source_nat") {
        const saved = await postJson(`${base}/set`, { filter: { general: { snat_mode: mode } } });
        if (saved?.result !== "saved") {
          toast(failure(saved, "The mode was not saved."), "bad");
          return;
        }
      }
      const response = await postJson(`${base}/apply`);
      if (response && !/fail|error/i.test(String(response.status ?? ""))) {
        toast("Changes applied.");
        setDirty(false);
      } else toast(failure(response, "Apply failed."), "bad");
      loadCategories();
      reload();
    });
  }

  async function download() {
    const response = await fetch(`${base}/download_rules`, { headers: session.token() ? { authorization: `Bearer ${session.token()}` } : {} });
    const blob = await response.blob();
    const link = document.createElement("a");
    link.href = URL.createObjectURL(blob);
    link.download = `${entrypoint}_rules.csv`;
    link.click();
    URL.revokeObjectURL(link.href);
  }

  async function upload(file) {
    if (!file) return;
    const payload = await file.text();
    const response = await postJson(`${base}/upload_rules`, { payload });
    const problems = Array.isArray(response?.validations) ? response.validations : [];
    if (response?.status === "failed") toast("Import failed.", "bad");
    else if (problems.length) toast(problems.map((item) => `#${item.sequence ?? "?"} ${item.field ?? ""}: ${item.message}`).join(" "), "bad");
    else toast(`Imported: ${response?.inserted ?? 0} added, ${response?.updated ?? 0} updated.`);
    changed();
  }

  const renderField = (field, state, onChange) => {
    if (field.style === "net_selector" && netOptions?.single) {
      return <NetSelector value={state?.value ?? ""} onChange={onChange} data={netOptions} placeholder={entrypoint === "source_nat" && field.id === "rule.target" ? "Interface address" : ""} />;
    }
    if (field.style === "port_selector" && portOptions?.single) {
      return <NetSelector value={state?.value ?? ""} onChange={onChange} data={portOptions} singleLabel={field.id === "rule.local-port" ? "Single port" : undefined} />;
    }
    return undefined;
  };

  const cell = (col, row) => {
    switch (col.formatter) {
      case "rowtoggle": {
        if (!isManaged(row)) return null;
        const on = entrypoint === "d_nat" ? row[col.id] === "0" : row[col.id] === "1";
        return <Switch checked={on} label={on ? "Enabled" : "Disabled"} disabled={readonly} onChange={() => toggle(row)} />;
      }
      case "category":
        return row.categories ? <CategoryTags colors={row.category_colors} /> : null;
      case "interfaces":
        return <InterfacesCell row={row} column={col.id} />;
      case "alias":
        return <AliasCell row={row} column={col.id} entrypoint={entrypoint} />;
      case "any":
        return anyCell(row, col.id);
      case "boolean":
        return row[col.id] === "1" ? "✓" : "";
      default:
        return row[`%${col.id}`] ?? row[col.id] ?? "";
    }
  };

  const commandCell = (row) => {
    if (!isManaged(row)) {
      return (
        <a className="icon" href="#/system_advanced_firewall.php" title="Lookup rule reference" aria-label="Lookup rule reference">
          <LinkIcon size={15} />
        </a>
      );
    }
    if (readonly) return null;
    return (
      <>
        <button type="button" className="icon" title="Move selected rule before this rule" aria-label="Move selected rule before this rule" onClick={() => moveBefore(row)}>
          <ArrowLeft size={15} />
        </button>
        <button type="button" className="icon" title={row.log == "1" ? "Disable Logging" : "Enable Logging"} aria-label={row.log == "1" ? "Disable Logging" : "Enable Logging"} onClick={() => toggleLog(row)}>
          {row.log == "1" ? <Bell size={15} /> : <BellOff size={15} />}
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
    );
  };

  const span = columns.length + 2;
  const ruleRow = (row, depth) => (
    <tr key={row.uuid} className={[(row.enabled === "0" || row.disabled === "1") ? "off fw-row-disabled" : ""].join(" ")}>
      <td className="pick">
        {isManaged(row) && !readonly ? (
          <input
            type="checkbox"
            aria-label="Select rule"
            checked={picked.has(row.uuid)}
            onChange={() =>
              setPicked((now) => {
                const next = new Set(now);
                next.has(row.uuid) ? next.delete(row.uuid) : next.add(row.uuid);
                return next;
              })
            }
          />
        ) : null}
      </td>
      {columns.map((col, index) => (
        <td key={col.id} style={index === 0 && depth ? { paddingLeft: `${depth * 18}px` } : undefined}>
          {cell(col, row)}
        </td>
      ))}
      <td className="actions">{commandCell(row)}</td>
    </tr>
  );

  const body = [];
  for (const bucket of buckets) {
    const Icon = bucket.icon;
    const open = expanded[bucket.uuid];
    body.push(
      <tr key={`b-${bucket.uuid}`} className="fw-group-row">
        <td colSpan={span}>
          <button type="button" className="fw-tree" aria-expanded={open} onClick={() => setExpanded((now) => ({ ...now, [bucket.uuid]: !now[bucket.uuid] }))}>
            {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />} <Icon size={14} /> {bucket.label}
          </button>
        </td>
      </tr>,
    );
    if (!open) continue;
    for (const child of bucket.children) {
      if (!child.folder) {
        body.push(ruleRow(child, 1));
        continue;
      }
      const folderOpen = expanded[child.folder] !== false;
      body.push(
        <tr key={`f-${child.folder}`} className="fw-group-row fw-folder">
          <td colSpan={span}>
            <button type="button" className="fw-tree" style={{ paddingLeft: 18 }} aria-expanded={folderOpen} onClick={() => setExpanded((now) => ({ ...now, [child.folder]: !folderOpen }))}>
              {folderOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />} <CategoryTags colors={child.colors} /> {child.label}
            </button>
          </td>
        </tr>,
      );
      if (folderOpen) child.children.forEach((row) => body.push(ruleRow(row, 2)));
    }
  }

  const managed = rows.filter(isManaged);
  const allPicked = managed.length > 0 && managed.every((row) => picked.has(row.uuid));
  const expandAll = () => {
    const anyClosed = buckets.some((bucket) => !expanded[bucket.uuid]);
    setExpanded(Object.fromEntries(Object.keys(expanded).concat(buckets.map((b) => b.uuid)).map((key) => [key, anyClosed])));
  };

  return (
    <>
      {dirty ? (
        <div className="apply-banner" role="alert">
          <span>The configuration has been changed. You must apply the changes in order for them to take effect.</span>
          <button type="button" className="btn primary" disabled={applying} onClick={apply}>
            {applying ? <LoaderCircle size={15} className="spin" /> : null} Apply
          </button>
        </div>
      ) : null}
      {entrypoint === "source_nat" ? (
        <section className="panel fw-section">
          <div className="field">
            <div className="field-label">
              <label htmlFor="snat_mode">Mode</label>
            </div>
            <div className="field-control">
              <select
                id="snat_mode"
                value={mode ?? ""}
                onChange={(event) => {
                  setMode(event.target.value);
                  setDirty(true);
                }}
              >
                {modeOptions.map((opt) => (
                  <option key={opt.key} value={opt.key}>{opt.label}</option>
                ))}
              </select>
            </div>
          </div>
        </section>
      ) : null}
      {hidden ? null : (
        <section className="panel grid fw-grid">
          <header className="panel-head">
            <div className="fw-toolbar">
              <label className="fw-catfilter" title="Categories">
                <Tag size={14} />
                <MultiSelect
                  id={`${entrypoint}-category-filter`}
                  value={catFilter}
                  options={categories.map((cat) => ({ key: cat.uuid, label: cat.used > 0 ? `${cat.name} (${cat.used})` : cat.name }))}
                  onChange={(value) => {
                    setCatFilter(value);
                    setCurrent(1);
                  }}
                  placeholder="Categories"
                />
              </label>
              <button
                type="button"
                className={tree ? "btn primary" : "btn"}
                title="Show categories as folders"
                aria-pressed={tree}
                onClick={() => {
                  writeTree(treeKey, !tree);
                  setTree(!tree);
                }}
              >
                <Layers size={15} />
              </button>
              <button type="button" className="btn" title="Expand/Collapse all" onClick={expandAll}>
                <ChevronsDown size={15} />
              </button>
            </div>
            <div className="grow" />
            <label className="search-box">
              <Search size={15} />
              <input value={phrase} placeholder="Search" aria-label="Search" onChange={(event) => { setPhrase(event.target.value); setCurrent(1); }} />
            </label>
            <button type="button" className="icon" aria-label="Refresh" title="Refresh" onClick={reload}>
              <RefreshCw size={15} className={loading ? "spin" : ""} />
            </button>
          </header>
          {data?.errorMessage ? <div className="notice bad"><p>{data.errorMessage}</p></div> : null}
          <div className={loading ? "table-wrap stale" : "table-wrap"}>
            <table>
              <thead>
                <tr>
                  <th className="pick">
                    {!readonly ? (
                      <input type="checkbox" aria-label="Select all" checked={allPicked} onChange={() => setPicked(allPicked ? new Set() : new Set(managed.map((row) => row.uuid)))} />
                    ) : null}
                  </th>
                  {columns.map((col) => (
                    <th key={col.id} style={col.width ? { width: `${col.width}px` } : undefined}>
                      {col.formatter === "category" ? <Tag size={14} aria-label="Category" /> : col.formatter === "rowtoggle" ? <span title="Enabled">✓</span> : col.formatter === "interfaces" || col.id === "interface" ? <Network size={14} aria-label="Network interface" /> : col.label}
                    </th>
                  ))}
                  <th className="actions">Commands</th>
                </tr>
              </thead>
              <tbody>
                {body}
                {!rows.length && !loading ? (
                  <tr>
                    <td colSpan={span} className="empty">No results found!</td>
                  </tr>
                ) : null}
              </tbody>
            </table>
          </div>
          <footer className="grid-foot">
            {!readonly ? (
              <>
                <button type="button" className="btn primary" title="Add" onClick={() => setEditing({ uuid: null })}>
                  <Plus size={15} /> Add
                </button>
                <button type="button" className="btn" title="Enable selected" aria-label="Enable selected" disabled={!picked.size} onClick={() => toggleSelected(true)}>
                  <SquareCheck size={15} />
                </button>
                <button type="button" className="btn" title="Disable selected" aria-label="Disable selected" disabled={!picked.size} onClick={() => toggleSelected(false)}>
                  <Square size={15} />
                </button>
                <button type="button" className="btn danger" title="Delete selected" disabled={!picked.size} onClick={() => remove([...picked])}>
                  <Trash2 size={15} /> Delete selected
                </button>
                <button type="button" className="btn" title="Import csv" onClick={() => fileRef.current?.click()}>
                  <Upload size={15} />
                </button>
                <input ref={fileRef} type="file" accept=".csv,text/csv" hidden onChange={(event) => { upload(event.target.files?.[0]); event.target.value = ""; }} />
                <button type="button" className="btn" title="Export as csv" onClick={download}>
                  <Download size={15} />
                </button>
              </>
            ) : null}
            <div className="grow" />
            <span className="faint small">
              {total ? `Showing ${size > 0 ? (current - 1) * size + 1 : 1} to ${size > 0 ? Math.min(total, current * size) : total} of ${total} entries` : "0 entries"}
            </span>
            <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setCurrent(1); }}>
              {ROW_COUNTS.map((n) => <option key={n} value={n}>{n > 0 ? n : "All"}</option>)}
            </select>
            <button type="button" className="icon" aria-label="Previous page" disabled={current <= 1} onClick={() => setCurrent(current - 1)}>
              <ChevronRight size={16} style={{ transform: "rotate(180deg)" }} />
            </button>
            <button type="button" className="icon" aria-label="Next page" disabled={current >= pages} onClick={() => setCurrent(current + 1)}>
              <ChevronRight size={16} />
            </button>
          </footer>
        </section>
      )}
      <section className="panel fw-section">
        <button type="button" className={dirty ? "btn primary" : "btn"} disabled={applying} onClick={apply}>
          {applying ? <LoaderCircle size={15} className="spin" /> : null} Apply
        </button>
      </section>
      {editing ? (
        <RecordDialog
          title="Edit Rule"
          form={fields}
          recordKey="rule"
          api={api}
          uuid={editing.uuid}
          copy={editing.copy}
          renderField={renderField}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            loadCategories();
            changed();
          }}
        />
      ) : null}
    </>
  );
}

const SourceNat = () => <NatRules entrypoint="source_nat" />;
const DestinationNat = () => <NatRules entrypoint="d_nat" />;
const OneToOneNat = () => <NatRules entrypoint="one_to_one" />;
const NptNat = () => <NatRules entrypoint="npt" />;

export const pages = {
  "/ui/firewall/source_nat": { feature: null, parts: [{ type: "fwSourceNat" }] },
  "/ui/firewall/d_nat": { feature: null, parts: [{ type: "fwDestinationNat" }] },
  "/ui/firewall/one_to_one": { feature: null, parts: [{ type: "fwOneToOneNat" }] },
  "/ui/firewall/npt": { feature: null, parts: [{ type: "fwNpt" }] },
};

export const parts = {
  fwSourceNat: SourceNat,
  fwDestinationNat: DestinationNat,
  fwOneToOneNat: OneToOneNat,
  fwNpt: NptNat,
};
